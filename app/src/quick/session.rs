//! The session's work on the workbench (`app/src/quick.rs`'s `impl
//! Workbench`): reading and saving the card, running Sandhill's R
//! templates in the project's R session, and the card's edits. The
//! session lives in `Workbench::quick`; nothing here holds it across an
//! await, and no closure given to `update_quick` reaches the workbench
//! again (nsh's signals take the value out while it changes).

use std::rc::Rc;

use sandhill_proto::{Call, QuickCardTable, QuickRequest, QuickResult};
use serde_json::Value;

use super::guided::running::begin;
use super::{Edit, GuideRecord, Inputs, Item, Quick, apply, merge};
use crate::daemon::Daemon;
use crate::workbench::Workbench;

impl Quick {
    /// A session for a project whose record says it has a Guide, with its
    /// fields owned by the current owner (the window's).
    pub fn new(record: GuideRecord) -> Self {
        Quick {
            record,
            inputs: Some(Inputs::new()),
            ..Quick::default()
        }
    }
}

impl Workbench {
    /// `f` of the session, when the project has one (tracked: a `dynamic`
    /// calling it draws again when the session changes).
    pub fn with_quick<R>(&self, f: impl FnOnce(&Quick) -> R) -> Option<R> {
        self.quick.with(|q| q.as_ref().map(f))
    }

    /// `f` of the session, untracked: for actions.
    pub fn with_quick_untracked<R>(&self, f: impl FnOnce(&Quick) -> R) -> Option<R> {
        self.quick.with_untracked(|q| q.as_ref().map(f))
    }

    /// Changes the session, when there is one. `f` must not reach the
    /// workbench's session again.
    pub fn update_quick(&self, f: impl FnOnce(&mut Quick)) {
        if self.quick.with_untracked(Option::is_some) {
            self.quick.update(|q| {
                if let Some(q) = q {
                    f(q);
                    // A guided analysis compares its first factor (Q1362).
                    q.de.by_order = q.analysis.is_some();
                    crate::quick::guided::running::follow_busy(q, crate::workbench::now_ms());
                }
            });
        }
    }

    /// The project has a Guide (an explored table or a guided analysis).
    pub fn has_quick(&self) -> bool {
        self.quick.with_untracked(Option::is_some)
    }

    /// The project opened with `record` (or none): its session is made,
    /// kept or dropped, as `open_panes` does today.
    pub fn quick_set_record(&self, record: Option<GuideRecord>) {
        match record {
            Some(record) if self.has_quick() => self.update_quick(|q| q.record = record),
            Some(record) => {
                let quick = self.in_window(|| Quick::new(record));
                self.quick.set(Some(quick));
            }
            None => self.quick.set(None),
        }
    }

    /// The text typed in one of the card's fields.
    pub fn quick_input(&self, pick: fn(&Inputs) -> nsh_core::prelude::Signal<String>) -> String {
        self.with_quick_untracked(|q| q.inputs.map(|i| pick(&i).get_untracked()))
            .flatten()
            .unwrap_or_default()
    }

    /// The card entry of the table shown.
    pub fn quick_table(&self) -> Option<QuickCardTable> {
        self.with_quick_untracked(|quick| {
            let shown = quick.shown.as_deref()?;
            quick.card.tables.iter().find(|t| t.name == shown).cloned()
        })
        .flatten()
    }

    pub fn quick_save_card(&self) {
        self.quick_save_card_answer(None);
    }

    /// Saves the card in the session folder; `answer` replies to an agent's
    /// request once it is saved.
    pub fn quick_save_card_answer(&self, answer: Option<(u64, Value)>) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let Some(card) = self.with_quick_untracked(|q| q.card.clone()) else {
            return;
        };
        let saved = daemon.call_in_order::<Value>(Call::SaveQuickCard { project, card });
        let wb = self.clone();
        self.task(async move {
            let saved = saved
                .await
                .map_err(|err| format!("The card couldn't be saved: {}", super::plain_error(&err)));
            if let Some((id, result)) = answer {
                daemon.fire(Call::Answer {
                    id,
                    result: saved.as_ref().ok().map(|_| result),
                    error: saved.as_ref().err().cloned(),
                });
            }
            if let Err(err) = saved {
                wb.update_quick(|q| q.error = Some(err));
            }
        });
    }

    /// Shows a problem in the Guide (`guided_fail`).
    pub fn quick_fail(&self, message: &str) {
        let message = message.to_string();
        self.update_quick(|q| q.error = Some(message));
    }

    /// Puts the tables a run made on the card; returns those with rows
    /// (`guided_add_tables`).
    pub fn quick_add_tables(
        &self,
        tables: impl IntoIterator<Item = sandhill_proto::QuickTable>,
    ) -> Vec<String> {
        let mut made = Vec::new();
        let tables: Vec<_> = tables.into_iter().collect();
        self.update_quick(|quick| {
            for table in tables {
                merge(&mut quick.card, &table);
                apply_guide(quick);
                quick.tables.retain(|t| t.name != table.name);
                if table.rows > 0 {
                    made.push(table.name.clone());
                }
                quick.tables.push(table);
            }
        });
        self.quick_save_card();
        made
    }

    /// Applies a Guide's design to its table once the table is on the card
    /// (`apply_guide`), and saves the card.
    pub fn quick_apply_guide(&self) {
        let mut applied = false;
        self.update_quick(|q| applied = apply_guide(q));
        if applied {
            self.quick_save_card();
        }
    }

    /// Runs `requests` one after another in the session's R, then `done`
    /// with what each returned; the first failure stops them and shows in
    /// the Guide. Explore's form of `guided_run` (no step, no inputs to
    /// check); guided steps keep their own.
    pub fn quick_run(
        &self,
        busy: &str,
        requests: Vec<QuickRequest>,
        done: impl FnOnce(&Workbench, Vec<QuickRequest>, Vec<QuickResult>) + 'static,
    ) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let Some((loaded, running)) =
            self.with_quick_untracked(|q| (q.loaded_in.clone(), q.busy.is_some()))
        else {
            return;
        };
        let Some(session) = loaded else {
            self.quick_fail("R isn't ready yet. Wait for the tables to load.");
            return;
        };
        if running {
            return;
        }
        self.update_quick(|q| {
            begin(q, &session, busy);
            q.error = None;
            q.sentence = None;
        });
        let wb = self.clone();
        self.task(async move {
            let mut results = Vec::new();
            let mut failed = None;
            for request in &requests {
                let run = daemon.call::<QuickResult>(Call::QuickRun {
                    session: session.clone(),
                    project: project.clone(),
                    request: request.clone(),
                    guided_step: None,
                });
                match run.await {
                    Ok(result) => results.push(result),
                    Err(err) => {
                        failed = Some(super::plain_error(&err));
                        break;
                    }
                }
            }
            if wb.project_path().as_deref() != Some(&project)
                || wb
                    .with_quick_untracked(|q| q.loaded_in.as_deref() != Some(&session))
                    .unwrap_or(true)
            {
                return;
            }
            wb.update_quick(|q| {
                q.busy = None;
                q.made = true;
            });
            match failed {
                Some(err) => wb.update_quick(|q| q.error = Some(err)),
                None => done(&wb, requests, results),
            }
        });
    }

    /// A change to the card, kept at once.
    pub fn quick_edit(&self, edit: Edit) {
        let stays = matches!(
            edit,
            Edit::Group(..)
                | Edit::SetLevels(..)
                | Edit::AddLevel(..)
                | Edit::RenameLevel(..)
                | Edit::AddFactor(_)
                | Edit::CombineFactors(_)
                | Edit::RenameFactor(..)
                | Edit::RemoveFactor(_)
                | Edit::MoveFactor(..)
                | Edit::ReferenceLevel(..)
                | Edit::MoveLevel(..)
                | Edit::RemoveLevel(..)
        );
        // One change to the Guide for the card and the steps it outdates
        // (`batch`): drawn twice in a turn, the Guide was drawn anew, its
        // page back at the top (Juanjose, 2026-12-14).
        nsh_core::prelude::batch(|| {
            self.update_quick(|quick| {
                let shown = quick.shown.clone();
                apply(&mut quick.card, shown.as_deref(), edit);
                if !stays {
                    quick.open = None;
                }
            });
            self.quick_save_card();
            // A factor changed: the sample table in R follows.
            self.sc_conditions_changed();
            self.guided_sync_samples(false);
        });
    }

    /// Opens or closes a fact on the card.
    pub fn quick_toggle(&self, item: Item) {
        self.update_quick(|quick| {
            quick.open = if quick.open == Some(item) {
                None
            } else {
                Some(item)
            };
        });
    }
}

// ---- Starting, reading tables -----------------------------------------------

use sandhill_proto::client::ClientError;
use sandhill_proto::{
    DirEntry, EntryKind, GuidedAnalysis, GuidedInputRole, Known, QuickArchiveCounts,
    QuickArchiveOpened, QuickArchiveSelection, QuickCard, QuickFrom, QuickPlot, QuickPlotBatch,
    QuickTable, QuickTableKind, StepRun, quick_archive_stem, quick_table_stem,
};
use serde_json::json;

use super::archive::{ArchivePicker, TABLE_TYPES};
use super::guided::carried::{started, starts, still_busy, why_failed};
use super::guided::running::Stop;
use super::{
    GeoSymbols, KeepReason, Keeping, TableLoad, add_differential_table, apply_colour,
    colour_factor, file_safe, is_archive, is_excel, is_table, methods, missing, plot_label,
    plots_for, quick_kernel, readme, replay_symbols_request, samples, session_name, settings,
    sheet_columns, symbols_request, take_imported_sheet, usable, variable_name,
};
use nsh_core::prelude::*;

/// What the Guide says while its R starts.
pub(crate) const STARTING_R: &str = "Starting R…";
/// The same while the new R reads the project's tables.
pub(crate) const READING_TABLES: &str = "Reading your tables…";

impl Workbench {
    /// The project opened: its Guide's record is looked for (on the disk
    /// here, through the daemon on a server), the session made, and, in a
    /// trusted folder, started. The guided layout follows the record.
    pub fn quick_opened(&self) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let wb = self.clone();
        let local = self.host == sandhill_link::LOCAL;
        self.task(async move {
            let record = if local {
                GuideRecord::on_disk(&project)
            } else {
                daemon
                    .call::<Vec<DirEntry>>(Call::ListDir {
                        path: format!("{project}/{}", GuideRecord::directory()),
                        sizes: false,
                        marks: false,
                    })
                    .await
                    .ok()
                    .and_then(|entries| GuideRecord::listed(&entries))
            };
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            wb.open_panes(&project, record);
            // An archive's counts to combine, chosen in Welcome.
            if let Some(counts) = crate::quick::welcome::take_pending_counts(&project) {
                wb.update_quick(|q| q.pending_counts = Some(counts));
            }
            if record.is_some() && wb.trusted() {
                wb.quick_start();
            }
        });
    }

    /// The session's start: its card, its fields, and an R session.
    pub fn quick_start(&self) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let Some(record) = self.with_quick_untracked(|q| q.record) else {
            return;
        };
        super::guided::ai_work::reads_again(self);
        self.update_quick(|quick| {
            quick.card_read = false;
            quick.loaded_in = None;
            quick.busy = None;
            quick.sheet.forget();
            // A run that it followed over a connection now lost is joined
            // again below.
            quick.runs.restart();
            if quick.work.as_ref().is_some_and(|work| work.carried) {
                quick.work = None;
                quick.running = None;
                quick.stop = Stop::No;
            }
        });
        // A guided analysis's record says whether it runs in R or Python:
        // read for the first time, its kernel starts once it is.
        // Immunofluorescence images start no R: their steps run on the
        // daemon. ATAC-seq's R starts once the peaks are counted.
        let atac = self
            .guided_analysis()
            .is_some_and(|analysis| no_r_yet(&analysis));
        let python = self
            .with_quick_untracked(|q| {
                q.analysis
                    .as_ref()
                    .map(super::single_cell::python::is_python)
            })
            .flatten();
        let start_later = record == GuideRecord::Analysis && python.is_none();
        match python {
            _ if start_later || atac => {}
            Some(true) => self.py_start(),
            _ => self.quick_start_r(),
        }
        // The project's run first, and then the record: one that ended
        // before the first answer has its result in the second.
        let analysis = (record == GuideRecord::Analysis).then(|| {
            let run = daemon.call_in_order::<Option<StepRun>>(Call::CurrentStepRun {
                project: project.clone(),
            });
            let analysis = daemon.call_in_order::<GuidedAnalysis>(Call::GuidedRead {
                project: project.clone(),
            });
            async move { (run.await, analysis.await) }
        });
        let read = daemon.call::<QuickCard>(Call::QuickCard {
            project: project.clone(),
        });
        let wb = self.clone();
        self.task(async move {
            let read = read.await;
            let analysis = match analysis {
                Some(read) => Some(read.await),
                None => None,
            };
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            wb.update_quick(|quick| {
                match read {
                    Ok(card) => quick.card = card,
                    Err(err) => {
                        quick.error = Some(format!(
                            "The card can't be read: {}",
                            super::plain_error(&err)
                        ))
                    }
                }
                quick.card_read = true;
            });
            // A session Welcome's New Table… started types its first table.
            if crate::quick::welcome::take_pending_new_table(&project) {
                wb.quick_new_table();
            }
            // The same file opened again, its copy changed since (Q1223).
            if let Some(again) = crate::quick::one_file::take_again(&project) {
                wb.update_quick(|q| q.again = Some(again));
            }
            // A session a Guide's Explore This Table started: its table is
            // measurements by group with the Guide's design (Q1150).
            if let Some(pending) = crate::quick::welcome::take_pending_guide(&project) {
                wb.update_quick(|q| q.pending_guide = Some(pending));
                wb.quick_apply_guide();
            }
            // A guided analysis's record, and where its linked inputs are.
            if let Some((run, analysis)) = analysis {
                let atac = analysis.as_ref().is_ok_and(no_r_yet);
                let python = analysis
                    .as_ref()
                    .is_ok_and(super::single_cell::python::is_python);
                let mut refused = None;
                let run = run.unwrap_or_else(|err| {
                    tracing::warn!("cannot ask for the project's run: {err:#}");
                    let said = err.downcast_ref::<ClientError>();
                    refused = said
                        .is_some_and(|err| matches!(err, ClientError::Remote(_)))
                        .then(|| super::plain_error(&err));
                    None
                });
                wb.sc_load_asked(analysis, run.as_ref());
                wb.guided_check_links();
                wb.guided_join(run);
                wb.guided_ask_drawable();
                if let Some(why) = refused {
                    wb.guided_refused(why);
                }
                crate::step_news::show_pressed(&wb);
                super::guided::ai_work::read_cards(&wb);
                if start_later && !atac {
                    if python {
                        wb.py_start();
                    } else {
                        wb.quick_start_r();
                    }
                }
            }
            wb.quick_show_enrichment_numbers();
            let own = untracked(|| wb.bottom.console.guide_session());
            wb.quick_session_changed(own, None);
        });
    }

    /// The session's own R: the newest R kernel, IRkernel first.
    pub(crate) fn quick_start_r(&self) {
        match quick_kernel(&self.kernels.get_untracked()) {
            Some(kernel) => {
                self.update_quick(|quick| {
                    quick.not_ready = false;
                    starts(quick, STARTING_R);
                });
                self.bottom.console.guide_kernel(self, kernel);
            }
            None => self.update_quick(|quick| quick.not_ready = true),
        }
    }

    /// Whether the Guide or explored table runs in `kernel`: any R, or the
    /// Python it chose. Not while it needs none yet.
    pub(crate) fn quick_runs_in(&self, kernel: &str) -> bool {
        self.with_quick_untracked(|q| match &q.analysis {
            Some(analysis) if no_r_yet(analysis) => false,
            Some(analysis) if super::single_cell::python::is_python(analysis) => {
                q.python.kernel.as_deref() == Some(kernel)
            }
            None if q.record == GuideRecord::Analysis => false,
            _ => self.kernels.with_untracked(|kernels| {
                kernels
                    .iter()
                    .any(|k| k.name == kernel && k.language.eq_ignore_ascii_case("r"))
            }),
        })
        .unwrap_or(false)
    }

    /// The Guide's or explored table's own session became ready, or didn't
    /// start (`failed`): the tables are read into it. It takes no other: a
    /// notebook's R that the Console showed was once taken for its own, the
    /// tables read into it and the steps run there (2026-12-07).
    pub fn quick_session_changed(&self, current: Option<(String, String)>, failed: Option<String>) {
        let Some((record, analysis_read, card_read, loaded_in)) = self.with_quick_untracked(|q| {
            (
                q.record,
                q.analysis.is_some(),
                q.card_read,
                q.loaded_in.clone(),
            )
        }) else {
            return;
        };
        if record == GuideRecord::Analysis && !analysis_read {
            return;
        }
        if self.guide_is_python() {
            return self.py_session_changed(current, failed);
        }
        let Some((session, _)) = current else {
            if let Some(err) = failed {
                self.update_quick(|quick| {
                    if started(quick, STARTING_R) {
                        quick.error = Some(format!("R didn't start: {err}"));
                        quick.rerun = None;
                    }
                });
                super::guided::ai_work::r_settled(self);
            }
            return;
        };
        if !card_read {
            return;
        }
        if loaded_in.as_deref() == Some(&session) {
            self.update_quick(|quick| {
                started(quick, STARTING_R);
            });
            return;
        }
        self.update_quick(|quick| {
            quick.loaded_in = Some(session.clone());
            quick.runs.after = None;
            quick.stopped = quick.stopped.filter(|stopped| stopped.at_ms.is_some());
        });
        self.quick_load(session, TableLoad::All);
    }

    /// Reads the folder's tables into `session`, or just a repaired input.
    pub fn quick_load(&self, session: String, mode: TableLoad) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        if matches!(mode, TableLoad::All) && self.guided_load_later() {
            return;
        }
        // RT-qPCR and Western blot read none of the user's tables into R
        // when it starts: the machine's exports and the imager's pictures
        // aren't tables, and each step reads what it uses.
        if matches!(mode, TableLoad::All)
            && self
                .with_quick_untracked(|q| {
                    q.analysis.as_ref().is_some_and(|a| {
                        matches!(
                            a.kind,
                            sandhill_proto::GuidedKind::Rtqpcr
                                | sandhill_proto::GuidedKind::WesternBlot
                        )
                    })
                })
                .unwrap_or(false)
        {
            return self.bench_load(session, daemon, project);
        }
        let Some(quick) = self.with_quick_untracked(Quick::clone) else {
            return;
        };
        let only_new = matches!(mode, TableLoad::New);
        let relinked = match &mode {
            TableLoad::Relinked(file, _) => Some(file.clone()),
            _ => None,
        };
        let combine = if relinked.is_none() {
            quick.pending_counts.clone()
        } else {
            None
        };
        self.update_quick(|q| {
            if relinked.is_none() {
                q.pending_counts = None;
            }
            q.busy = Some(
                if combine.is_some() {
                    "Combining counts…"
                } else {
                    READING_TABLES
                }
                .into(),
            );
            q.error = why_failed(q);
        });
        let mut taken: Vec<String> = quick.card.tables.iter().map(|t| t.name.clone()).collect();
        let mut known: Vec<_> = quick
            .card
            .tables
            .iter()
            .filter(|table| relinked.as_ref().is_none_or(|file| table.file == *file))
            .cloned()
            .collect();
        let organism = usable(&quick.card.organism);
        let listed = relinked.is_none().then(|| {
            daemon.call::<Vec<DirEntry>>(Call::ListDir {
                path: project.clone(),
                sizes: false,
                marks: false,
            })
        });
        // An analysis keeps its inputs in `data/` on either device.
        let guided = quick.analysis.is_some();
        // A GEO study's counts are read with their annotation, so its
        // symbols label the genes (`guided::load_geo_counts_request`).
        let geo: Option<(String, Option<String>, Option<String>)> =
            quick.analysis.as_ref().and_then(|analysis| {
                let (counts, _) = analysis.downloaded_counts()?;
                Some((
                    counts.file.clone(),
                    super::guided::geo_annotation(analysis).map(str::to_owned),
                    analysis.geo_symbol_package.clone(),
                ))
            });
        // A FASTQ analysis's count table (in results/reads/) and its sample
        // sheet (in data/reads/) aren't in the folders listed below.
        let inputs: Vec<String> = quick
            .analysis
            .iter()
            .flat_map(|analysis| &analysis.inputs)
            .filter(|input| {
                relinked.is_none()
                    && (input.role.is_counts() || input.role == GuidedInputRole::SampleSheet)
                    && is_table(&input.file)
            })
            .map(|input| input.file.clone())
            .collect();
        let geo_sources = quick
            .analysis
            .iter()
            .flat_map(|analysis| &analysis.inputs)
            .filter(|input| {
                matches!(
                    input.role,
                    GuidedInputRole::SeriesMatrix | GuidedInputRole::GeneAnnotation
                )
            })
            .map(|input| input.file.clone())
            .collect::<Vec<_>>();
        let data = (guided && relinked.is_none()).then(|| {
            daemon.call::<Vec<DirEntry>>(Call::ListDir {
                path: format!("{project}/data"),
                sizes: false,
                marks: false,
            })
        });
        // Tables typed in Sandhill (New Table…) live in `tables/`.
        let typed = relinked.is_none().then(|| {
            daemon.call::<Vec<DirEntry>>(Call::ListDir {
                path: format!("{project}/{}", super::measure::TABLES),
                sizes: false,
                marks: false,
            })
        });
        let results = (matches!(mode, TableLoad::All)
            && known.iter().any(|t| t.file.starts_with("results/")))
        .then(|| {
            daemon.call::<Vec<DirEntry>>(Call::ListDir {
                path: format!("{project}/results"),
                sizes: false,
                marks: false,
            })
        });
        let wb = self.clone();
        self.task(async move {
            let mut problems = Vec::new();
            let mut files: Vec<String> = if let Some(listed) = listed {
                match listed.await {
                    Ok(entries) => entries
                        .into_iter()
                        .filter(|e| e.kind == EntryKind::File && is_table(&e.name))
                        .map(|e| e.name)
                        .collect(),
                    Err(err) => {
                        problems.push(format!(
                            "The session folder can't be read: {}",
                            super::plain_error(&err)
                        ));
                        Vec::new()
                    }
                }
            } else {
                relinked.iter().cloned().collect()
            };
            if let Some(data) = data {
                match data.await {
                    Ok(entries) => files.extend(
                        entries
                            .into_iter()
                            .filter(|e| e.kind == EntryKind::File && is_table(&e.name))
                            .map(|e| format!("data/{}", e.name)),
                    ),
                    Err(err) => problems.push(format!(
                        "The data folder can't be read: {}",
                        super::plain_error(&err)
                    )),
                }
            }
            if let Some(typed) = typed {
                // No `tables/` folder yet is no problem.
                if let Ok(entries) = typed.await {
                    files.extend(
                        entries
                            .into_iter()
                            .filter(|e| e.kind == EntryKind::File && is_table(&e.name))
                            .map(|e| format!("{}/{}", super::measure::TABLES, e.name)),
                    );
                }
            }
            // GEO's source files stay in the project but aren't Explore
            // tables. The annotation is read together with the counts.
            files.retain(|file| !geo_sources.contains(file));
            // The FASTQ analysis's own sheet of reads and the Report's
            // methods aren't Explore tables (Juanjose, 2026-12-07, Q876).
            if guided {
                files.retain(|file| !guided_own_file(file));
            }
            for file in inputs {
                if !files.contains(&file) {
                    files.push(file);
                }
            }
            files.sort();
            let saved: Vec<String> = if let Some(results) = results {
                match results.await {
                    Ok(entries) => entries
                        .into_iter()
                        .filter(|e| e.kind == EntryKind::File)
                        .map(|e| format!("results/{}", e.name))
                        .collect(),
                    Err(err) => {
                        problems.push(format!(
                            "The results folder can't be read: {}",
                            super::plain_error(&err)
                        ));
                        Vec::new()
                    }
                }
            } else {
                Vec::new()
            };
            let run = |request: QuickRequest| {
                daemon.call::<QuickResult>(Call::QuickRun {
                    session: session.clone(),
                    project: project.clone(),
                    request,
                    guided_step: None,
                })
            };
            if guided {
                taken.push(samples::TABLE.into());
                // The Guide owns `samples`, including in older projects
                // with an imported table of that name.
                for table in known.iter_mut().filter(|t| t.name == samples::TABLE) {
                    table.name = variable_name(samples::TABLE, None, &taken);
                    taken.push(table.name.clone());
                }
            }
            let mut wanted: Vec<(String, Option<String>, String)> = Vec::new();
            if !only_new {
                wanted.extend(
                    known
                        .iter()
                        .filter(|t| files.contains(&t.file) || saved.contains(&t.file))
                        .map(|t| (t.file.clone(), t.sheet.clone(), t.name.clone())),
                );
            }
            for file in files
                .iter()
                .filter(|f| !known.iter().any(|t| &t.file == *f))
            {
                let sheets: Vec<Option<String>> = if is_excel(file) {
                    match run(QuickRequest::Sheets { file: file.clone() }).await {
                        Ok(result) => result.sheets.into_iter().map(Some).collect(),
                        Err(err) => {
                            problems.push(format!("{file}: {err:#}"));
                            continue;
                        }
                    }
                } else {
                    vec![None]
                };
                let many = sheets.len() > 1;
                for sheet in sheets {
                    let name = variable_name(file, sheet.as_deref().filter(|_| many), &taken);
                    taken.push(name.clone());
                    wanted.push((file.clone(), sheet, name));
                }
            }
            let mut loaded = Vec::new();
            for (file, sheet, name) in wanted {
                let previous = known.iter().find(|t| t.file == file && t.sheet == sheet);
                let geo = geo.as_ref().filter(|(counts, ..)| *counts == file);
                // An existing card entry without a label keeps using IDs.
                let first_geo_load = geo.is_some() && previous.is_none();
                let request = match geo {
                    Some((_, annotation, _)) => super::guided::load_geo_counts_request(
                        file.clone(),
                        name,
                        annotation.as_deref(),
                        organism.as_deref().filter(|_| first_geo_load),
                    ),
                    None => QuickRequest::Load {
                        file: file.clone(),
                        sheet,
                        name,
                    },
                };
                match run(request).await {
                    Ok(QuickResult {
                        table: Some(table),
                        facts,
                        ..
                    }) => {
                        let symbols =
                            facts["column"]
                                .as_str()
                                .filter(|_| first_geo_load)
                                .map(|column| GeoSymbols {
                                    column: column.into(),
                                    package: facts["package"].as_str().map(str::to_owned),
                                });
                        let again = previous.and_then(|t| {
                            replay_symbols_request(
                                t,
                                organism.as_deref(),
                                geo.and_then(|(_, _, package)| package.as_deref()),
                                |label| table.columns.iter().any(|c| c.name == label),
                            )
                        });
                        if let Some(request) = again
                            && let Err(err) = run(request).await
                        {
                            problems.push(format!("{file}: the gene symbols: {err:#}"));
                        }
                        loaded.push((table, symbols));
                    }
                    Ok(_) => problems.push(format!("{file}: the table didn't come back")),
                    Err(err) => problems.push(format!("{file}: {err:#}")),
                }
            }
            let mut combined = None;
            if let Some(QuickArchiveCounts { files, file }) = combine {
                let name = variable_name(&file, None, &taken);
                match run(QuickRequest::CombineCounts { files, file, name }).await {
                    Ok(QuickResult {
                        table: Some(table),
                        sentence,
                        ..
                    }) => {
                        combined = Some((table.name.clone(), sentence));
                        loaded.push((table, None));
                    }
                    Ok(_) => problems.push("The combined counts table didn't come back.".into()),
                    Err(err) => problems.push(format!(
                        "Could not combine the counts: {}",
                        super::plain_error(&err)
                    )),
                }
            }
            if wb.project_path().as_deref() != Some(&project)
                || wb
                    .with_quick_untracked(|q| q.loaded_in.as_deref() != Some(&session))
                    .unwrap_or(true)
            {
                return;
            }
            let sentence = if let Some((name, sentence)) = combined {
                wb.update_quick(|quick| {
                    quick.shown = Some(name);
                    quick.made = true;
                });
                sentence
            } else {
                None
            };
            wb.quick_loaded(session, loaded, problems, mode);
            if sentence.is_some() {
                wb.update_quick(|quick| quick.sentence = sentence);
            }
        });
    }

    /// RT-qPCR's or Western blot's R has started: it reads the tables that
    /// the figures on the pages were drawn from, which only the R that drew
    /// them has, so that their Options… draws (Juanjose, 2026-12-26).
    fn bench_load(&self, session: String, daemon: Rc<Daemon>, project: String) {
        let tables = self
            .guided_analysis()
            .map(|analysis| super::guided::figure_options::drawn_from(&analysis))
            .unwrap_or_default();
        let wb = self.clone();
        let ready = move || {
            wb.update_quick(|q| {
                q.busy = still_busy(q);
                q.error = why_failed(q);
            });
            wb.guided_resume();
        };
        if tables.is_empty() {
            return ready();
        }
        self.update_quick(|q| {
            q.busy = Some(READING_TABLES.into());
            q.error = why_failed(q);
        });
        let wb = self.clone();
        self.task(async move {
            for request in tables {
                let read = daemon.call::<QuickResult>(Call::QuickRun {
                    session: session.clone(),
                    project: project.clone(),
                    request,
                    guided_step: None,
                });
                // A figure's Options… says it when its table is needed.
                if let Err(err) = read.await {
                    tracing::warn!("cannot read a figure's table: {err:#}");
                }
            }
            let here = wb.with_quick_untracked(|q| q.loaded_in.as_deref() == Some(&session));
            if here == Some(true) && wb.project_path().as_deref() == Some(&project) {
                ready();
            }
        });
    }

    fn quick_loaded(
        &self,
        session: String,
        loaded: Vec<(QuickTable, Option<GeoSymbols>)>,
        problems: Vec<String>,
        mode: TableLoad,
    ) {
        let relinked = matches!(mode, TableLoad::Relinked(..));
        let recovered_counts = matches!(mode, TableLoad::Relinked(_, role) if role.is_counts());
        let new_names: Vec<String> = loaded.iter().map(|(t, _)| t.name.clone()).collect();
        // A full read that read nothing (the session refused it, or the
        // files are missing) left no table in the session to show.
        let all = matches!(mode, TableLoad::All);
        let read_nothing = all && new_names.is_empty() && !problems.is_empty();
        if !loaded.is_empty() {
            crate::agents::quick::add_explore_tables(self, loaded.iter().map(|(table, _)| table));
        }
        let mut shown = None;
        let mut sheet = 0;
        self.update_quick(|quick| {
            quick.busy = still_busy(quick);
            // From here, not after: a step that waits for the tables
            // starts as soon as nothing is busy.
            sheet = quick.sheet.begins();
            quick.error = (!problems.is_empty())
                .then(|| problems.join("\n"))
                .or_else(|| why_failed(quick));
            for (table, symbols) in loaded {
                merge(&mut quick.card, &table);
                if let Some(GeoSymbols { column, package }) = symbols {
                    if let Some(known) = quick.card.tables.iter_mut().find(|t| t.name == table.name)
                    {
                        known.labels = Some(Known::found(column));
                    }
                    if let Some(package) = package
                        && let Some(analysis) = &mut quick.analysis
                    {
                        // The daemon already recorded the package on disk.
                        analysis.geo_symbol_package = Some(package);
                    }
                }
                quick.tables.retain(|t| t.name != table.name);
                quick.tables.push(table);
            }
            shown = quick
                .shown
                .clone()
                .filter(|name| quick.tables.iter().any(|t| &t.name == name))
                .or_else(|| quick.card.tables.first().map(|t| t.name.clone()));
        });
        // ATAC-seq's groups come from Your reads, not from the sample names
        // the table reader guesses from.
        if self.is_peaks() {
            self.atac_group_factor();
        }
        self.quick_save_card();
        if let Some(name) = shown.filter(|_| !read_nothing) {
            let front = untracked(|| self.body_open()) && !self.side.data.ended_in_front(&name);
            if matches!(mode, TableLoad::New) || !relinked && !self.guide_selected() && !front {
                self.quick_show(session.clone(), name);
            } else if !relinked && !self.guide_selected() {
                // The tables are read a while after the project opens: what
                // was opened meanwhile stays in front (Juanjose, 2026-12-23).
                self.quick_show_in(session.clone(), name, false);
            } else {
                // At startup the table is one click away, but the Guide
                // stays selected until the user opens another tab.
                self.update_quick(|quick| select_source(quick, &name));
            }
        }
        // A sample sheet provides every column other than the sample names.
        let mut wanted = false;
        let mut from_import = None;
        self.update_quick(|q| {
            wanted = std::mem::take(&mut q.sheet_wanted);
            if wanted {
                from_import = take_imported_sheet(q, &new_names);
            }
        });
        let found = from_import.clone().or_else(|| {
            self.with_quick_untracked(|q| {
                if wanted
                    || q.card
                        .factors
                        .as_ref()
                        .is_some_and(|f| f.from == QuickFrom::Told)
                {
                    return None;
                }
                let single_cell = super::single_cell::analysis(q).is_some();
                let supplied = q.analysis.as_ref().and_then(|a| {
                    a.inputs
                        .iter()
                        .find(|i| i.role == GuidedInputRole::SampleSheet)
                });
                sheet_columns(q)
                    .into_iter()
                    .find(|(table, _)| {
                        (new_names.contains(&table.name) || recovered_counts)
                            && (!relinked && !single_cell
                                || supplied.is_some_and(|i| table.file == i.file))
                    })
                    .map(|(table, key)| (table.name.clone(), key))
            })
            .flatten()
        });
        if let Some((table, key)) = found {
            let from = if from_import.is_some() {
                QuickFrom::Told
            } else {
                QuickFrom::Found
            };
            if from == QuickFrom::Told {
                self.quick_save_card();
            }
            self.quick_factors_from(table, key, from);
        } else {
            self.update_quick(|q| {
                // Groups that the analyst set need no sheet.
                let told = |known: &Known<_>| known.from == QuickFrom::Told;
                let read = !q.card.factors.as_ref().is_some_and(told)
                    && super::supplied_sheet(q).is_some();
                q.sheet.ends(sheet, all.then_some(!read));
            });
            if wanted {
                self.quick_fail(
                    "A sample sheet needs a column with sample names and at least one other column for a factor.",
                );
            } else if relinked {
                // A relinked count table: the sample table in R follows.
                self.guided_sync_samples(false);
            }
        }
        if relinked {
            self.side.variables.refresh(self);
        }
        // A typed table's result, worked out again in the new R.
        if matches!(mode, TableLoad::All) {
            self.measure_again();
        }
        // A run that waited for R to start again goes first, once its groups
        // are the sample sheet's.
        let reading = self.with_quick_untracked(|q| q.sheet.reading()) == Some(true);
        if matches!(mode, TableLoad::All) && !reading && self.guided_resume() {
            return;
        }
        self.sc_maybe_read();
    }

    /// Reads sample factors from a sheet in the order they were written.
    pub fn quick_factors_from(&self, table: String, key: String, from: QuickFrom) {
        let session = self.with_quick_untracked(|q| q.loaded_in.clone()).flatten();
        let (Some(daemon), Some(project), Some(session)) =
            (self.daemon(), self.project_path(), session)
        else {
            return self.update_quick(|q| q.sheet.forget());
        };
        let mut turn = 0;
        self.update_quick(|q| turn = q.sheet.begins());
        // A single-cell analysis's sheet says so in Your samples.
        let single_cell = self
            .with_quick_untracked(|q| super::single_cell::analysis(q).is_some())
            .unwrap_or(false);
        if single_cell {
            self.guide.sc.update(|sc| sc.sheet_error = None);
        }
        let read = daemon.call::<QuickResult>(Call::QuickRun {
            session,
            project: project.clone(),
            request: QuickRequest::Factors { table, key },
            guided_step: None,
        });
        let wb = self.clone();
        self.task(async move {
            let read = read.await;
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            let mut save = false;
            let mut sheet_error = None;
            let gave = read.as_ref().is_ok_and(|sheet| !sheet.factors.is_empty());
            wb.update_quick(|quick| match read {
                Ok(result) if !result.factors.is_empty() => {
                    let matches_sample = |sample: &String| {
                        result
                            .factors
                            .iter()
                            .any(|f| f.assignments.iter().any(|(s, _)| s == sample))
                    };
                    let overlaps = if single_cell {
                        super::single_cell::input_names(quick).any(matches_sample)
                    } else {
                        quick
                            .card
                            .tables
                            .iter()
                            .filter_map(|t| t.samples.as_ref().and_then(Known::usable))
                            .flatten()
                            .any(matches_sample)
                    };
                    if !overlaps && single_cell {
                        sheet_error = Some(
                            "None of the sample sheet's samples match the Cell Ranger samples."
                                .into(),
                        );
                    } else if !overlaps
                        && from == QuickFrom::Told
                        && quick.card.tables.iter().any(|t| t.samples.is_some())
                    {
                        quick.error = Some(
                            "None of the sample sheet's samples match the sample columns in this session.".into(),
                        );
                    } else if from == QuickFrom::Told
                        || quick
                            .card
                            .factors
                            .as_ref()
                            .is_none_or(|f| f.from != QuickFrom::Told)
                    {
                        let mut incoming = result.factors;
                        let previous = usable(&quick.card.factors).unwrap_or_default();
                        for factor in previous {
                            if !incoming.iter().any(|f| f.name == factor.name) {
                                incoming.push(factor);
                            }
                        }
                        quick.card.factors = Some(Known {
                            value: incoming,
                            from,
                        });
                        save = true;
                    }
                }
                other => {
                    let problem = match other {
                        Ok(_) => "The sample sheet has no sample factors.".into(),
                        Err(err) => super::plain_error(&err),
                    };
                    if single_cell {
                        sheet_error = Some(problem);
                    } else {
                        quick.error = Some(problem);
                    }
                }
            });
            if single_cell {
                wb.guide.sc.update(|sc| sc.sheet_error = sheet_error);
            }
            if save {
                wb.quick_save_card();
                wb.sc_conditions_changed();
                wb.guided_sync_samples(false);
            }
            // Last: what waited for the groups starts now.
            wb.update_quick(|q| q.sheet.ends(turn, Some(gave)));
            let reading = wb.with_quick_untracked(|q| q.sheet.reading()) == Some(true);
            if reading || wb.guided_resume() {
                return;
            }
            wb.sc_maybe_read();
        });
    }

    /// The Guide tab is the one in front.
    pub fn guide_selected(&self) -> bool {
        untracked(|| self.guide_active())
    }

    /// Shows a table (or a made one) in the Data Explorer; a table typed in
    /// Sandhill shows in the Guide instead, its grid there.
    pub fn quick_show(&self, session: String, name: String) {
        self.quick_show_in(session, name, true);
    }

    /// [`Self::quick_show`], in front or behind what is there.
    fn quick_show_in(&self, session: String, name: String, front: bool) {
        self.update_quick(|quick| select_source(quick, &name));
        let typed = self
            .with_quick_untracked(|q| {
                q.card
                    .tables
                    .iter()
                    .any(|t| t.name == name && t.measure.as_ref().is_some_and(|m| m.typed))
            })
            .unwrap_or(false);
        if typed {
            return;
        }
        if front {
            self.side.data.open(self, session, vec![name]);
        } else {
            self.side.data.open_behind(self, session, vec![name]);
        }
    }

    /// Shows a table a template made, keeping the card on its source.
    pub fn quick_view_output(&self, name: String) {
        let Some(Some(session)) = self.with_quick_untracked(|q| q.loaded_in.clone()) else {
            return;
        };
        self.update_quick(|quick| quick.viewing = Some(name.clone()));
        self.side.data.open(self, session, vec![name]);
    }

    /// The Guide's table capsules pick the table shown. A table typed in
    /// Sandhill shows in the Guide, its grid there.
    pub fn quick_pick(&self, name: String) {
        let typed = self
            .with_quick_untracked(|q| {
                q.card
                    .tables
                    .iter()
                    .any(|t| t.name == name && t.measure.as_ref().is_some_and(|m| m.typed))
            })
            .unwrap_or(false);
        if typed {
            self.update_quick(|quick| select_source(quick, &name));
            return;
        }
        let Some(Some(session)) = self.with_quick_untracked(|q| q.loaded_in.clone()) else {
            return;
        };
        self.quick_show(session, name);
    }

    // ---- Gene symbols, plots and analyses ------------------------------------

    /// Adds a first column of gene symbols to `table`; plots then label genes
    /// by them.
    pub fn quick_add_symbols(&self, table: String) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let Some(Some((session, request))) = self.with_quick_untracked(|quick| {
            let session = quick.loaded_in.clone().filter(|_| quick.busy.is_none())?;
            let organism = usable(&quick.card.organism);
            let request = quick
                .card
                .tables
                .iter()
                .find(|t| t.name == table)
                .and_then(|t| symbols_request(t, organism.as_deref(), None))?;
            Some((session, request))
        }) else {
            return;
        };
        self.update_quick(|quick| {
            begin(quick, &session, "Adding gene symbols…");
            quick.error = None;
            quick.sentence = None;
        });
        let added = daemon.call::<QuickResult>(Call::QuickRun {
            session,
            project: project.clone(),
            request,
            guided_step: None,
        });
        let wb = self.clone();
        self.task(async move {
            let added = added.await;
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            let mut saved = false;
            wb.update_quick(|quick| {
                quick.busy = None;
                match added {
                    Ok(result) => {
                        let column = result.facts["column"].as_str().map(str::to_string);
                        if column.is_some()
                            && let Some(package) = result.facts["package"].as_str()
                            && let Some(analysis) = &mut quick.analysis
                            && let Some((counts, _)) = analysis.downloaded_counts()
                            && quick
                                .card
                                .tables
                                .iter()
                                .any(|t| t.name == table && t.file == counts.file)
                        {
                            analysis.geo_symbol_package = Some(package.into());
                        }
                        quick.sentence = result.sentence;
                        quick.made = true;
                        apply(&mut quick.card, Some(&table), Edit::Labels(column));
                        saved = true;
                    }
                    Err(err) => quick.error = Some(super::plain_error(&err)),
                }
            });
            if saved {
                wb.quick_save_card();
                wb.guided_labels_changed(&table);
            }
        });
    }

    /// Use IDs Instead: plots of `table` name genes by their IDs again.
    pub fn quick_use_ids(&self, table: String) {
        self.update_quick(|quick| apply(&mut quick.card, Some(&table), Edit::Labels(None)));
        self.quick_save_card();
        self.guided_labels_changed(&table);
    }

    /// Find Changed Genes' Run, from the counts table shown.
    pub fn quick_analyze(&self) {
        let Some(table) = self.quick_table() else {
            return;
        };
        let formula = self.quick_input(|i| i.formula);
        let reduced = self.quick_input(|i| i.reduced);
        let request = self
            .with_quick_untracked(|quick| {
                let mut taken: Vec<_> = quick
                    .card
                    .tables
                    .iter()
                    .map(|t| t.name.clone())
                    .chain(quick.outputs.iter().map(|(name, _)| name.clone()))
                    .collect();
                quick
                    .de
                    .request(&quick.card, &table, &formula, &reduced, &mut taken)
            })
            .flatten();
        match request {
            Some(request) => self.quick_run_analysis(request),
            None => self.quick_fail(
                "Choose a counts table, sample factors and a comparison. For your own formula, fill in the design and list coefficients before choosing one.",
            ),
        }
    }

    /// Runs Find Changed Genes (or reads a design's coefficients).
    pub fn quick_run_analysis(&self, request: QuickRequest) {
        if let Some(problem) =
            sandhill_daemon::quick::differential_design::request_problem(&request)
        {
            return self.quick_fail(&problem);
        }
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let Some(Some((session, gene_ids))) = self.with_quick_untracked(|quick| {
            let session = quick.loaded_in.clone().filter(|_| quick.busy.is_none())?;
            let gene_ids = match &request {
                QuickRequest::Differential { table, .. } => quick
                    .card
                    .tables
                    .iter()
                    .find(|t| &t.name == table)
                    .and_then(|t| usable(&t.gene_ids)),
                _ => None,
            };
            Some((session, gene_ids))
        }) else {
            return;
        };
        let reading = matches!(&request, QuickRequest::DeCoefficients { .. });
        self.update_quick(|quick| {
            let words = if reading {
                "Checking the design…"
            } else {
                "Finding changed genes…"
            };
            begin(quick, &session, words);
            quick.error = None;
            quick.sentence = None;
        });
        let run = daemon.call::<QuickResult>(Call::QuickRun {
            session: session.clone(),
            project: project.clone(),
            request: request.clone(),
            guided_step: None,
        });
        let wb = self.clone();
        self.task(async move {
            let run = run.await;
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            let mut first = None;
            let mut heatmaps = Vec::new();
            let mut sentence = None;
            let mut made = false;
            wb.update_quick(|quick| {
                quick.busy = None;
                match run {
                    Ok(result) if reading => {
                        quick.de.coefficients = Some((request, result.coefficients))
                    }
                    Ok(result) => {
                        made = true;
                        quick.made = true;
                        sentence = result.sentence;
                        first = result.differential.first().map(|r| r.table.name.clone());
                        let first_new = quick.card.tables.len();
                        for output in result.differential {
                            add_differential_table(quick, output, gene_ids);
                        }
                        heatmaps = quick.card.tables[first_new..]
                            .iter()
                            .filter(|table| table.kind.value == QuickTableKind::Results)
                            .map(|table| QuickRequest::Plot {
                                plot: QuickPlot::ResultsHeatmap,
                                table: table.name.clone(),
                                settings: Box::new(settings(&quick.card, table, "")),
                                output: None,
                            })
                            .collect();
                    }
                    Err(err) => quick.error = Some(super::plain_error(&err)),
                }
            });
            if !made {
                return;
            }
            wb.quick_save_card();
            if let Some(name) = first {
                wb.quick_show(session, name);
            }
            if heatmaps.is_empty() {
                wb.update_quick(|quick| quick.sentence = sentence);
            } else {
                wb.quick_run("Drawing the heatmaps…", heatmaps, move |wb, _, _| {
                    wb.update_quick(|quick| quick.sentence = sentence);
                });
            }
        });
    }

    /// Makes a plot (or the top genes table) from the table shown: Make
    /// Plots' buttons, whose plot opens in the plot window once drawn
    /// (Juanjose, 2026-12-07, question 825). An agent's request goes to
    /// [`Self::quick_run_plot`] and stays in the Console.
    pub fn quick_make(&self, plot: QuickPlot) {
        let show_gene = self.quick_input(|i| i.gene);
        self.plot_window.after_press(self, || {
            if let Err(err) = self.quick_run_plot(plot, None, &show_gene, None) {
                self.quick_fail(&super::plain_error(&err));
            }
        });
    }

    /// Makes `plot` from `table` (else the table shown); `answer` replies to
    /// an agent's request with what it made.
    pub fn quick_run_plot(
        &self,
        plot: QuickPlot,
        table: Option<&str>,
        show_gene: &str,
        answer: Option<u64>,
    ) -> anyhow::Result<()> {
        use anyhow::{Context as _, bail};

        let daemon = self
            .daemon()
            .context("The Explore window is disconnected.")?;
        let project = self
            .project_path()
            .context("There is no Explore session here.")?;
        let quick = self
            .with_quick_untracked(Quick::clone)
            .context("There is no Explore session here.")?;
        if let Some(busy) = &quick.busy {
            bail!("{busy} Wait for it to finish, then try again.");
        }
        let session = quick
            .loaded_in
            .clone()
            .context("R isn't ready to make plots yet.")?;
        let name = table
            .or(quick.shown.as_deref())
            .context("Choose a table first.")?;
        let table = quick
            .card
            .tables
            .iter()
            .find(|table| table.name == name && quick.tables.iter().any(|t| t.name == name))
            .with_context(|| format!("There is no loaded table named {name}."))?;
        let kind = table
            .kind
            .usable()
            .copied()
            .unwrap_or(QuickTableKind::Unknown);
        if !plots_for(kind).contains(&plot) {
            bail!(
                "{} is not available for this table. Check what the card says the table is.",
                plot_label(plot)
            );
        }
        let needs = missing(table, plot, show_gene);
        if !needs.is_empty() {
            bail!("{} needs {}.", plot_label(plot), needs.join(", "));
        }
        let mut settings = settings(&quick.card, table, show_gene);
        settings.colours = quick
            .analysis
            .as_ref()
            .and_then(|a| a.figure_colours.clone());
        if let Some(chosen) = &quick.colour_by {
            apply_colour(
                &mut settings,
                colour_factor(&quick.card, table, Some(chosen)),
            );
        }
        if matches!(
            plot,
            QuickPlot::Pca | QuickPlot::VariableHeatmap | QuickPlot::Correlation
        ) && table.differential.is_none()
            && let Some((design, Some(factor))) =
                quick
                    .de
                    .active_design(&quick.card, table, &self.quick_input(|i| i.formula))
        {
            settings.plot_batch = Some(Box::new(QuickPlotBatch { design, factor }));
        }
        let output = (plot == QuickPlot::TopGenes).then(|| {
            let taken: Vec<String> = quick
                .tables
                .iter()
                .map(|t| t.name.clone())
                .chain(quick.outputs.iter().map(|(n, _)| n.clone()))
                .collect();
            variable_name(&format!("{}_top_genes", table.name), None, &taken)
        });
        let from = table.name.clone();
        self.update_quick(|quick| {
            let words = format!("Making the {}…", plot_label(plot).to_lowercase());
            begin(quick, &session, words);
            quick.error = None;
            quick.sentence = None;
        });
        let made = daemon.call::<QuickResult>(Call::QuickRun {
            session,
            project: project.clone(),
            request: QuickRequest::Plot {
                plot,
                table: from.clone(),
                settings: Box::new(settings),
                output,
            },
            guided_step: None,
        });
        let wb = self.clone();
        self.task(async move {
            let made = made.await;
            if let Some(id) = answer {
                let (result, error) = match &made {
                    Ok(result) => (
                        Some(json!({
                            "plot": plot, "table": from, "summary": result.sentence,
                            "numbers": result.facts, "output": result.output,
                        })),
                        None,
                    ),
                    Err(err) => (None, Some(super::plain_error(err))),
                };
                daemon.fire(Call::Answer { id, result, error });
            }
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            let mut show = None;
            wb.update_quick(|quick| {
                quick.busy = None;
                match made {
                    Ok(result) => {
                        quick.made = true;
                        quick.sentence = result.sentence;
                        if let Some(output) = result.output {
                            quick.outputs.retain(|(n, _)| *n != output);
                            quick.outputs.push((output.clone(), from));
                            show = Some(output);
                        }
                    }
                    Err(err) => quick.error = Some(super::plain_error(&err)),
                }
            });
            if let Some(name) = show {
                wb.quick_view_output(name);
            }
        });
        Ok(())
    }

    /// Writes every table, with a Read_me sheet, to `results/<session>.xlsx`
    /// and the methods paragraph to `results/methods.txt`.
    pub fn quick_export(&self) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let Some(quick) = self.with_quick_untracked(Quick::clone) else {
            return;
        };
        let Some(session) = quick.loaded_in.clone() else {
            return;
        };
        if quick.busy.is_some() {
            return;
        }
        let name = self.quick_name();
        let workbook = format!("results/{}.xlsx", file_safe(&name));
        let mut sheets: Vec<(String, String)> = quick
            .card
            .tables
            .iter()
            .filter(|t| quick.tables.iter().any(|l| l.name == t.name))
            .map(|t| (t.name.clone(), t.name.clone()))
            .collect();
        sheets.extend(quick.outputs.iter().map(|(n, _)| (n.clone(), n.clone())));
        let workbook_call = QuickRequest::Workbook {
            path: workbook.clone(),
            readme: readme(&quick.card, &name),
            sheets,
        };
        // A typed table's Compare Groups adds its methods paragraph
        // (Script and Methods… says so).
        let mut methods_text = methods(&quick.card);
        if let Some((_, ui)) = &quick.measure
            && let Some(outcome) = ui.outcome.get_untracked()
        {
            methods_text.push_str("\n\n");
            methods_text.push_str(&super::measure::words::typographic(&outcome.result.methods));
            methods_text.push('\n');
        }
        // methods.txt first, so the workbook's run copies both to a kept
        // folder.
        let methods_written = daemon.call::<Value>(Call::WriteFile {
            path: format!("{project}/results/methods.txt"),
            text: methods_text,
            expected_mtime_ms: None,
            base64: false,
            create: false,
        });
        let shown_in = quick.card.kept.clone().unwrap_or_else(|| project.clone());
        self.update_quick(|quick| {
            begin(quick, &session, "Saving the workbook…");
            quick.error = None;
        });
        let wb = self.clone();
        self.task(async move {
            let written = match methods_written.await {
                Ok(_) => daemon
                    .call::<QuickResult>(Call::QuickRun {
                        session,
                        project: project.clone(),
                        request: workbook_call,
                        guided_step: None,
                    })
                    .await
                    .map(|_| ()),
                Err(err) => Err(err),
            };
            wb.update_quick(|quick| {
                quick.busy = None;
                match written {
                    Ok(()) => {
                        quick.made = true;
                        quick.exported = Some(format!("{shown_in}/{workbook}"));
                    }
                    Err(err) => {
                        quick.error =
                            Some(format!("Saving didn't work: {}", super::plain_error(&err)))
                    }
                }
            });
        });
    }

    // ---- Adding tables ------------------------------------------------------

    fn quick_add_paths(&self, paths: Vec<String>, sample_sheet: bool) {
        let Some(daemon) = self.daemon() else { return };
        let Some(waiting) = self.with_quick_untracked(|quick| {
            quick.busy.is_some() || quick.archive_picker.is_some() || quick.keeping.is_some()
        }) else {
            return;
        };
        if waiting {
            self.quick_fail("Wait for this step to finish before adding more tables.");
            return;
        }
        let (tables, archives): (Vec<_>, Vec<_>) = paths
            .into_iter()
            .filter(|p| is_table(p) || is_archive(p))
            .partition(|p| is_table(p));
        if archives.is_empty() {
            if tables.is_empty() {
                self.quick_fail(TABLE_TYPES);
            } else {
                self.quick_add_selected(tables, Vec::new(), false, sample_sheet);
            }
            return;
        }
        self.update_quick(|quick| {
            quick.busy = Some("Reading the archive…".into());
            quick.error = None;
        });
        let wb = self.clone();
        let project = self.project_path();
        self.task(async move {
            let picker = ArchivePicker::read(daemon, tables, archives, sample_sheet).await;
            if wb.project_path() != project {
                return;
            }
            wb.update_quick(|quick| {
                quick.busy = None;
                match picker {
                    Ok(picker) => quick.archive_picker = Some(picker),
                    Err(err) => {
                        quick.error = Some(format!(
                            "Could not read the archive: {}",
                            super::plain_error(&err)
                        ))
                    }
                }
            });
        });
    }

    /// The archive checklist's Open Tables (or Combine into One Counts
    /// Table).
    pub fn quick_open_archive_selection(&self, combine: bool) {
        let mut picker = None;
        self.update_quick(|quick| picker = quick.archive_picker.take());
        if let Some(picker) = picker {
            let (tables, archives, sample_sheet) = picker.into_selection();
            self.quick_add_selected(tables, archives, combine, sample_sheet);
        }
    }

    fn quick_add_selected(
        &self,
        tables: Vec<String>,
        archives: Vec<QuickArchiveSelection>,
        combine: bool,
        sample_sheet: bool,
    ) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        self.update_quick(|quick| {
            quick.busy = Some("Adding tables…".into());
            quick.error = None;
        });
        let wb = self.clone();
        self.task(async move {
            let added = if archives.is_empty() {
                daemon
                    .call::<Vec<String>>(Call::QuickAddTables {
                        project: project.clone(),
                        tables,
                    })
                    .await
                    .map(|_| None)
            } else {
                daemon
                    .call::<QuickArchiveOpened>(Call::QuickOpenArchives {
                        project: Some(project.clone()),
                        tables,
                        archives,
                        combine,
                    })
                    .await
                    .map(|opened| opened.combine)
            };
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            let mut session = None;
            wb.update_quick(|quick| {
                quick.busy = None;
                match added {
                    Ok(counts) => {
                        quick.sheet_wanted = sample_sheet;
                        if counts.is_some() {
                            quick.pending_counts = counts;
                        }
                        session = quick.loaded_in.clone();
                    }
                    Err(err) => {
                        quick.error = Some(format!(
                            "Could not add the tables: {}",
                            super::plain_error(&err)
                        ))
                    }
                }
            });
            if let Some(session) = session {
                wb.quick_load(session, TableLoad::New);
            }
        });
    }

    /// Add Tables…: tables chosen in this Mac's file window.
    pub fn quick_choose_tables(&self) {
        self.quick_choose_files(false);
    }

    /// Import a Sample Sheet…: a table of samples and their groups, added
    /// to the session and used for the groups.
    pub fn quick_import_sheet(&self) {
        self.quick_choose_files(true);
    }

    fn quick_choose_files(&self, sample_sheet: bool) {
        let wb = self.clone();
        self.task(async move {
            let dialog = crate::checks::OpenDialog::files()
                .multiple(!sample_sheet)
                .button_label(if sample_sheet { "Import" } else { "Open" });
            let Ok(Some(paths)) = crate::checks::pick_paths(dialog).await else {
                return;
            };
            let paths: Vec<String> = paths
                .into_iter()
                .map(|p| p.to_string_lossy().into_owned())
                .collect();
            wb.quick_add_paths(paths, sample_sheet);
        });
    }

    // ---- Keeping and closing ---------------------------------------------------

    /// The session's name: the kept folder's, else the file's it was
    /// opened from, else the first table's.
    pub fn quick_name(&self) -> String {
        let project = self.project_path();
        self.with_quick_untracked(|quick| {
            if let Some(kept) = &quick.card.kept {
                return crate::panes::files::names::base_name(kept).to_string();
            }
            // Opened from one file (Q1222): "PSA ELISA", "PSA ELISA 2".
            if quick.card.scratch
                && let Some(from) = &quick.card.opened_from
                && !from.name.is_empty()
            {
                return from.name.clone();
            }
            // Opened by a Guide's Explore This Table: "From LNCaP R1881 qPCR".
            if quick.card.scratch
                && let Some(g) = quick
                    .card
                    .tables
                    .iter()
                    .find_map(|t| t.measure.as_ref()?.from_guide.as_ref())
            {
                return format!("From {}", g.project);
            }
            if quick.card.scratch
                && let Some(first) = quick.card.sources.first()
            {
                let base = crate::panes::files::names::base_name(first);
                return quick_table_stem(base)
                    .or_else(|| quick_archive_stem(base))
                    .unwrap_or(base)
                    .to_owned();
            }
            // A session begun with New Table… has no file read in: its
            // first table typed in Sandhill names it, not its folder's id.
            if quick.card.scratch
                && let Some(first) = quick.card.tables.first()
            {
                let base = crate::panes::files::names::base_name(&first.file);
                return quick_table_stem(base).unwrap_or(base).to_owned();
            }
            project.as_deref().map(session_name).unwrap_or_default()
        })
        .unwrap_or_default()
    }

    /// The name a table explored in Sandhill's own storage goes by in the
    /// title bar's capsule (tracked): [`Self::quick_name`], as its keep
    /// question says it, since its folder is named by an id. `None` for a
    /// project, which its folder names.
    pub fn quick_capsule_name(&self) -> Option<String> {
        if self.with_quick(|q| q.card.scratch) != Some(true) {
            return None;
        }
        Some(self.quick_name()).filter(|name| !name.is_empty())
    }

    /// What the questions that closing and quitting ask call the project:
    /// what its capsule says.
    pub fn closing_name(&self) -> String {
        self.quick_capsule_name()
            .or_else(|| {
                let project = self.project_path()?;
                Some(crate::panes::files::names::base_name(&project).to_string())
            })
            .unwrap_or_else(|| "project".into())
    }

    /// Still only in Sandhill's storage: keeping asks where first.
    pub fn quick_unkept(&self) -> bool {
        self.with_quick_untracked(|q| q.card.scratch && q.card.kept.is_none())
            .unwrap_or(false)
    }

    /// The folder the session's files are in for the user: where it was
    /// kept, else its own.
    pub fn quick_folder(&self) -> Option<String> {
        let project = self.project_path();
        self.with_quick_untracked(|quick| {
            if quick.card.scratch {
                quick.card.kept.clone()
            } else {
                project
            }
        })
        .flatten()
    }

    /// The visible folder for a server Explore session. An unkept session's
    /// working folder is temporary, so start by its source instead.
    pub(crate) fn quick_server_save_start(&self) -> Option<String> {
        let project = self.project_path();
        self.with_quick_untracked(|quick| {
            if !quick.card.scratch {
                return project.clone();
            }
            quick.card.kept.clone().or_else(|| {
                quick
                    .card
                    .opened_from
                    .as_ref()
                    .map(|from| &from.file)
                    .or_else(|| quick.card.sources.first())
                    .and_then(|file| std::path::Path::new(file).parent())
                    .map(|parent| parent.to_string_lossy().into_owned())
                    .filter(|parent| {
                        project
                            .as_ref()
                            .is_none_or(|root| !crate::panes::files::names::within(parent, root))
                    })
            })
        })
        .flatten()
    }

    /// Asks where to keep the session, and under which name.
    pub fn quick_ask_keep(&self, reason: KeepReason) {
        let name = format!("{} (Sandhill)", self.quick_name());
        if let Some(Some(inputs)) = self.with_quick_untracked(|q| q.inputs) {
            inputs.keep_name.set(name);
        }
        if self.host != sandhill_link::LOCAL {
            let parent = self
                .quick_server_save_start()
                .or_else(|| self.device.about.get_untracked().map(|device| device.home))
                .unwrap_or_default();
            self.update_quick(|quick| {
                quick.keeping = Some(Keeping {
                    reason,
                    parent,
                    busy: false,
                    error: None,
                });
            });
            return;
        }
        self.update_quick(|quick| {
            // A table from a Guide's Explore This Table is kept in the
            // Guide's project folder (Q1150); a copy opened from one file
            // beside the file (Q1222).
            let guide = quick
                .card
                .tables
                .iter()
                .find_map(|t| t.measure.as_ref()?.from_guide.as_ref())
                .map(|g| g.folder.clone())
                .filter(|folder| std::path::Path::new(folder).is_dir());
            let opened = quick.card.opened_from.as_ref().and_then(|from| {
                std::path::Path::new(&from.file)
                    .parent()
                    .filter(|p| p.is_dir())
                    .map(|p| p.to_string_lossy().into_owned())
            });
            let parent = opened
                .or(guide)
                .or_else(|| {
                    quick
                        .card
                        .sources
                        .first()
                        .and_then(|s| std::path::Path::new(s).parent())
                        .map(|p| p.to_string_lossy().into_owned())
                })
                .or_else(|| std::env::var("HOME").ok())
                .unwrap_or_default();
            quick.keeping = Some(Keeping {
                reason,
                parent,
                busy: false,
                error: None,
            });
        });
    }

    /// Export…, Save Session… and Open as Project need a folder: they ask
    /// to keep the session first when it isn't kept.
    pub fn quick_needs_folder(&self, reason: KeepReason) {
        if self.quick_unkept() {
            self.quick_ask_keep(reason);
        } else {
            self.quick_after_keep(reason);
        }
    }

    /// Change… beside the folder the kept session goes in.
    pub fn quick_keep_change_folder(&self) {
        if self.host != sandhill_link::LOCAL {
            let start = self
                .with_quick_untracked(|q| {
                    q.keeping
                        .as_ref()
                        .map(|k| k.parent.clone())
                        .filter(|p| !p.is_empty())
                })
                .flatten();
            crate::welcome::folder_dialog::choose_project_folder(
                self,
                "Choose a Folder for the Session",
                "Keep It Here",
                start,
                |wb, folder| {
                    wb.update_quick(|quick| {
                        if let Some(keeping) = &mut quick.keeping {
                            keeping.parent = folder;
                            keeping.error = None;
                        }
                    });
                },
            );
            return;
        }
        let wb = self.clone();
        self.task(async move {
            let dialog = crate::checks::OpenDialog::folders().button_label("Keep It Here");
            let Ok(Some(paths)) = crate::checks::pick_paths(dialog).await else {
                return;
            };
            let Some(folder) = paths.into_iter().next() else {
                return;
            };
            wb.update_quick(|quick| {
                if let Some(keeping) = &mut quick.keeping {
                    keeping.parent = folder.to_string_lossy().into_owned();
                    keeping.error = None;
                }
            });
        });
    }

    /// Keep: makes the folder the user named, then does what asked for it.
    pub fn quick_keep(&self) {
        let name = self.quick_input(|i| i.keep_name);
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let Some(Some((reason, parent))) = self.with_quick_untracked(|q| {
            q.keeping
                .as_ref()
                .filter(|k| !k.busy)
                .map(|k| (k.reason, k.parent.clone()))
        }) else {
            return;
        };
        self.update_quick(|quick| {
            if let Some(keeping) = &mut quick.keeping {
                keeping.busy = true;
                keeping.error = None;
            }
        });
        let kept = daemon.call::<String>(Call::QuickKeep {
            project,
            parent,
            name,
        });
        let wb = self.clone();
        self.task(async move {
            let kept = kept.await;
            let mut done = false;
            match kept {
                Ok(folder) => {
                    if wb.host == sandhill_link::LOCAL {
                        crate::settings::remember_quick_session(&folder);
                    }
                    wb.update_quick(|quick| {
                        quick.card.kept = Some(folder);
                        quick.keeping = None;
                    });
                    done = true;
                }
                Err(err) => wb.update_quick(|quick| {
                    if let Some(keeping) = &mut quick.keeping {
                        keeping.busy = false;
                        keeping.error = Some(super::plain_error(&err));
                    }
                }),
            }
            if done {
                wb.quick_after_keep(reason);
            }
        });
    }

    /// What the folder was wanted for, once there is one.
    fn quick_after_keep(&self, reason: KeepReason) {
        match reason {
            KeepReason::Save => {}
            KeepReason::Export => self.quick_export(),
            KeepReason::Close => self.quick_finish_close(),
        }
    }

    /// Don't Keep: the session leaves nothing behind.
    pub fn quick_dont_keep(&self) {
        self.update_quick(|quick| quick.keeping = None);
        self.quick_finish_close();
    }

    pub fn quick_cancel_keep(&self) {
        self.update_quick(|quick| {
            if quick.keeping.as_ref().is_some_and(|k| !k.busy) {
                quick.keeping = None;
            }
        });
    }

    /// What runs in its own R or Python as the project closes (tracked).
    pub fn quick_at_work(&self) -> Option<super::guided::running::AtWork> {
        self.quick
            .with(|q| q.as_ref().and_then(super::guided::running::at_work))
    }

    /// Closing would ask whether to keep the session first: checked for
    /// every project before any of them ends.
    pub fn quick_would_ask(&self) -> bool {
        let unkept = self.quick_unkept();
        self.with_quick_untracked(|quick| {
            !quick.closing && (quick.keeping.is_some() || (quick.made && unkept))
        })
        .unwrap_or(false)
    }

    /// The project is asked to close. With something made and not kept, it
    /// asks whether to keep it, and stays open (`true`). Otherwise the
    /// session is ended and the project may close (`false`).
    pub fn quick_close_requested(&self) -> bool {
        let Some((closing, keeping, made)) =
            self.with_quick_untracked(|q| (q.closing, q.keeping.is_some(), q.made))
        else {
            return false;
        };
        if closing {
            return false;
        }
        if keeping {
            return true;
        }
        if made && self.quick_unkept() {
            self.quick_ask_keep(KeepReason::Close);
            return true;
        }
        self.quick_end_session();
        false
    }

    /// The project closes, or Sandhill quits: the background program stops
    /// what still runs for the Guide or explored table, and ends the R or
    /// Python they started, unless you or an agent used it too (Juanjose,
    /// 2026-12-23, Q1802 B). A session not kept then leaves Sandhill's
    /// storage. It goes on once the window has closed; quitting waits.
    fn quick_end_session(&self) {
        let Some(scratch) = self.with_quick_untracked(|q| q.card.scratch) else {
            return;
        };
        self.quick_leave();
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let closed = daemon.call_in_order::<Vec<String>>(Call::CloseProject {
            project: project.clone(),
        });
        let gone = scratch.then(|| daemon.call_in_order::<Value>(Call::QuickDiscard { project }));
        let host = self.host.clone();
        let devices = crate::devices::devices();
        let (done, waited) = tokio::sync::oneshot::channel::<()>();
        devices.clone().task(async move {
            // It answers once the R or Python has ended, which Recent, back
            // on screen by now, still counts.
            let _ = closed.await;
            devices.fetch_soon(&host);
            if let Some(gone) = gone {
                let _ = gone.await;
            }
            let _ = done.send(());
        });
        crate::quit::waits_for(async move {
            let _ = waited.await;
        });
    }

    /// The project closes, or everything is stopped (Stop All): what was
    /// being kept is the record. That is on its way to the background
    /// program when this returns; an agent's card stays there.
    pub(crate) fn quick_leave(&self) {
        self.blots_closing();
        self.update_quick(|quick| quick.closing = true);
        self.guided_leave();
        super::guided::ai_work::leaves(self);
        super::guided::ai_work::closing(self);
    }

    /// Stop All failed, and the project stays.
    pub(crate) fn quick_stays(&self) {
        self.update_quick(|quick| quick.closing = false);
        super::guided::ai_work::read_cards(self);
    }

    /// Ends the session and closes its project in the main window.
    fn quick_finish_close(&self) {
        self.quick_end_session();
        crate::shell::close_project_unasked(self);
    }
}

/// The card and the Data Explorer turn to `name`.
fn select_source(quick: &mut Quick, name: &str) {
    // A table picked closes the figure page shown (phase 5).
    quick.page = None;
    quick.shown = Some(name.to_string());
    quick.viewing = Some(name.to_string());
    quick.open = None;
    quick.sentence = None;
}

/// Immunofluorescence images and RT-qPCR run on the daemon; ATAC-seq's steps before
/// its region counts do too, and its R starts once Find the peaks has
/// handed them over.
fn no_r_yet(analysis: &GuidedAnalysis) -> bool {
    // A plan before sequencing needs no R until its reads are counted.
    if analysis.waits_for_reads() {
        return true;
    }
    match analysis.kind {
        sandhill_proto::GuidedKind::Brightfield
        | sandhill_proto::GuidedKind::Immunofluorescence => true,
        // A Western blot's first four steps run on the daemon; its R
        // starts with Normalise's figures (western-qpcr-plan.md, phase 4).
        sandhill_proto::GuidedKind::WesternBlot => !analysis.steps.iter().any(|s| {
            matches!(
                s.id,
                sandhill_proto::GuidedStepId::Normalise
                    | sandhill_proto::GuidedStepId::CompareGroups
            ) && s.status != sandhill_proto::GuidedStatus::NotRun
        }),
        // RT-qPCR's first four steps run on the daemon; its R starts once
        // Replicates and blanks is done (western-qpcr-plan.md, phase 2).
        sandhill_proto::GuidedKind::Rtqpcr => !analysis.steps.iter().any(|s| {
            matches!(
                s.id,
                sandhill_proto::GuidedStepId::WellChecks
                    | sandhill_proto::GuidedStepId::ReferenceGenes
                    | sandhill_proto::GuidedStepId::CompareGroups
            ) && s.status != sandhill_proto::GuidedStatus::NotRun
        }),
        sandhill_proto::GuidedKind::BulkAtacseq | sandhill_proto::GuidedKind::ChipCut => {
            !super::guided::reads::counted(analysis)
        }
        _ => false,
    }
}

/// A file a guided analysis writes for itself where tables are looked
/// for: its sheet of reads, and the Report's methods at the project's top.
/// Reopening the analysis never reads them as tables.
pub(crate) fn guided_own_file(file: &str) -> bool {
    file == sandhill_proto::READS_SHEET || file == sandhill_proto::REPORT_METHODS
}

#[cfg(test)]
mod own_files_tests {
    #[test]
    fn reopening_a_guided_analysis_never_reads_its_own_files_as_tables() {
        // Q876: methods.txt, written by the Report, read as a table said
        // "Could not read the table" each time the analysis reopened.
        assert!(super::guided_own_file("methods.txt"));
        assert!(super::guided_own_file(sandhill_proto::READS_SHEET));
        assert!(!super::guided_own_file("counts.csv"));
        assert!(!super::guided_own_file("results/methods.txt"));
    }
}

/// A Guide's Explore This Table (Q1150): once its table is on the card, the
/// table is measurements by group with the Guide's design, and shown.
/// Whether it was applied now.
fn apply_guide(q: &mut Quick) -> bool {
    let Some((file, _)) = &q.pending_guide else {
        return false;
    };
    let Some(ix) = q
        .card
        .tables
        .iter()
        .position(|t| t.file.ends_with(file.as_str()))
    else {
        return false;
    };
    let Some((_, facts)) = q.pending_guide.take() else {
        return false;
    };
    let t = &mut q.card.tables[ix];
    t.kind = sandhill_proto::Known::told(sandhill_proto::QuickTableKind::Measurements);
    t.question = None;
    t.measure = Some(facts);
    q.shown = Some(t.name.clone());
    true
}

#[cfg(test)]
mod guide_tests {
    use super::*;

    /// The design waits for its table: applied once the table is on the
    /// card, never to another table, and only once.
    #[test]
    fn a_guides_design_waits_for_its_table() {
        let mut q = Quick::default();
        let mut facts = sandhill_proto::MeasureFacts::new(Vec::new(), true, false);
        facts.from_guide = Some(sandhill_proto::FromGuide {
            guide: "image".into(),
            ..Default::default()
        });
        q.pending_guide = Some(("measures-per-sample.tsv".into(), facts));
        assert!(!apply_guide(&mut q));
        let table = |file: &str| {
            QuickCardTable {
            name: file.trim_end_matches(".tsv").into(),
            file: file.into(),
            ..serde_json::from_value(serde_json::json!({"name": "", "file": "", "kind": {"value": "unknown", "from": "found"}})).unwrap()
        }
        };
        q.card.tables.push(table("other.tsv"));
        assert!(!apply_guide(&mut q));
        q.card.tables.push(table("measures-per-sample.tsv"));
        assert!(apply_guide(&mut q));
        let t = &q.card.tables[1];
        assert_eq!(t.kind.value, sandhill_proto::QuickTableKind::Measurements);
        assert!(t.measure.as_ref().is_some_and(|m| m.from_guide.is_some()));
        assert!(q.card.tables[0].measure.is_none());
        assert!(q.pending_guide.is_none() && !apply_guide(&mut q));
    }
}
