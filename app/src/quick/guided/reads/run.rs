//! The FASTQ steps on the workbench: reading where the count is, the
//! review, Start, Stop and Continue Counting, following the job, Your
//! reads' changes, and handing the count table to Your samples
//! (`docs/protocol.md`, Bulk RNA-seq from FASTQ). Work a button starts
//! runs under the window's owner (`Workbench::task`), so it finishes
//! whatever is drawn meanwhile.

use std::time::Duration;

use nsh_core::prelude::*;
use sandhill_proto::{
    Call, GuidedAnalysis, GuidedInputRole, Known, QuickFactor, QuickFrom, ReadsCleanupPlan,
    ReadsFile, ReadsFound, ReadsKit, ReadsLane, ReadsOptions, ReadsOrganism, ReadsPlan,
    ReadsReferences, ReadsRunState, ReadsSelection, ReadsSheet, ReadsStage, TerminalInfo,
};

use super::{Choices, ReadsGuide, words};
use crate::workbench::Workbench;

/// How often the count's state is read while it runs.
const FOLLOW: Duration = Duration::from_secs(2);

impl Workbench {
    pub(super) fn reads_update(&self, f: impl FnOnce(&mut ReadsGuide)) {
        self.guide.reads.update(f);
    }

    /// The analysis, when it starts from FASTQ files.
    pub fn reads_analysis(&self) -> Option<GuidedAnalysis> {
        self.guided_analysis().filter(super::is_reads)
    }

    pub(super) fn reads_selection(&self) -> Option<ReadsSelection> {
        self.guide
            .reads
            .with_untracked(|r| r.atac.draft.as_ref().map(|draft| draft.selection.clone()))
            .or_else(|| {
                self.reads_analysis()
                    .and_then(|a| a.reads.map(|r| r.selection))
            })
    }

    /// The record was read: where the count is, the reference's date, the
    /// files set aside and the sample sheet.
    pub fn reads_open(&self) {
        let (Some(daemon), Some(project), Some(analysis)) =
            (self.daemon(), self.project_path(), self.reads_analysis())
        else {
            return;
        };
        let selection = analysis
            .reads
            .as_ref()
            .map(|r| r.selection.clone())
            .expect("a FASTQ analysis");
        let single_cell = super::is_cell_reads(&analysis);
        if self
            .guide
            .reads
            .with_untracked(|r| r.project.as_deref() != Some(project.as_str()))
        {
            self.guide.reads.set(ReadsGuide {
                project: Some(project.clone()),
                single_cell,
                ..ReadsGuide::default()
            });
        }
        if !single_cell && analysis.kind != sandhill_proto::GuidedKind::ChipCut {
            self.reads_check_ends(&selection);
        }
        if analysis.kind.peaks() {
            self.atac_open(&analysis);
            return;
        }
        if !single_cell {
            self.pipeline_open(&analysis);
        }
        // A run of several experiments: its last step's facts, read again
        // with each record read (after counting, Make and Move).
        if analysis.splits_experiments() {
            self.experiments_load();
        }
        super::banners::follow(&crate::welcome::host_label(&self.host), &daemon);
        let state = daemon.call::<ReadsRunState>(Call::ReadsState {
            project: project.clone(),
        });
        let folder = words::common_folder(&selection);
        let found = folder.map(|folder| {
            daemon.call::<ReadsFound>(Call::FindReads {
                folder,
                single_cell,
            })
        });
        let sheet_file = analysis
            .inputs
            .iter()
            .find(|i| i.role == GuidedInputRole::SampleSheet)
            .map(|i| format!("{}/{}", project.trim_end_matches('/'), i.file));
        let sheet = sheet_file
            .map(|path| daemon.call::<ReadsSheet>(Call::ReadReadsSheet { path, single_cell }));
        let counted = super::counted(&analysis);
        let wb = self.clone();
        self.task(async move {
            let state = state.await;
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            let running = state.as_ref().is_ok_and(|s| words::running(s.stage));
            // A quick count made beside the full pipeline's waits for Use
            // These Counts: its Read quality is read, nothing handed over.
            let ready = state.as_ref().is_ok_and(|s| {
                super::state_has_counts(s) && (single_cell || s.counts_in_use) && !counted
            });
            let beside = state
                .as_ref()
                .is_ok_and(|s| !single_cell && s.counts.is_some() && !s.counts_in_use);
            let made = state
                .as_ref()
                .is_ok_and(|s| !single_cell && s.counts.is_some());
            let not_started = state
                .as_ref()
                .is_ok_and(|s| s.stage == ReadsStage::NotStarted && s.started_at.is_none());
            wb.reads_update(|r| match state {
                Ok(state) => {
                    r.state = Some(state);
                    r.state_error = None;
                }
                Err(err) => r.state_error = Some(format!("{err:#}")),
            });
            wb.reads_maybe_cleanup();
            // A new analysis opens on Your reads, where the organism and
            // the samples are checked before anything is counted.
            if not_started {
                wb.update_quick(|q| {
                    if q.step_open.is_none() {
                        q.step_open = Some(sandhill_proto::GuidedStepId::Reads);
                    }
                });
            }
            if running {
                wb.reads_follow();
            }
            if ready {
                wb.reads_counts_ready();
            }
            if beside {
                wb.reads_read_quality();
            }
            if made {
                wb.reads_compare();
            }
            if (running || not_started) && !counted {
                wb.reads_plan();
            }
            if let Some(found) = found {
                let found = found.await.map_err(|err| format!("{err:#}"));
                wb.reads_update(|r| r.found = Some(found));
            }
            if let Some(sheet) = sheet {
                let sheet = sheet.await.map_err(|err| format!("{err:#}"));
                wb.reads_update(|r| r.sheet = Some(sheet));
            } else {
                wb.reads_update(|r| r.sheet = None);
            }
        });
    }

    /// Reads the review's plan with Change…'s options.
    pub fn reads_plan(&self) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let (options, smaller, reviewed) = self
            .guide
            .reads
            .with_untracked(|r| (r.options.clone(), r.smaller_index, r.plan.is_some()));
        self.reads_update(|r| {
            r.planning = true;
            r.plan_error = None;
        });
        // Use the Smaller Index: the background program's own review for it.
        let plan = daemon.call::<ReadsPlan>(if smaller {
            Call::PlanReadsSmallerIndex {
                project: project.clone(),
                options: (reviewed || options != ReadsOptions::default()).then(|| options.clone()),
            }
        } else {
            Call::PlanReads {
                project: project.clone(),
                options: options.clone(),
            }
        });
        let references = daemon.call::<ReadsReferences>(Call::ListReadsReferences);
        let wb = self.clone();
        self.task(async move {
            let plan = plan.await;
            let references = references.await.ok();
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            wb.reads_update(|r| {
                if r.options != options || r.smaller_index != smaller {
                    return;
                }
                r.planning = false;
                match plan {
                    Ok(plan) => {
                        r.built_on = references.and_then(|refs| {
                            refs.entries
                                .into_iter()
                                .find(|e| e.reference.folder == plan.reference.reference.folder)
                                .map(|e| e.built_on)
                        });
                        r.allow_login_node &= plan.scheduler.is_some();
                        r.options = plan.options.clone();
                        r.plan = Some(plan);
                    }
                    Err(err) => r.plan_error = Some(format!("{err:#}")),
                }
            });
        });
    }

    /// Set Up and Count (or Count the Reads): the review, in place.
    pub fn reads_review(&self) {
        self.reads_update(|r| {
            r.reviewing = true;
            r.choices = None;
            r.action_error = None;
        });
        self.reads_plan();
    }

    pub fn reads_cancel_review(&self) {
        let smaller = self.guide.reads.with_untracked(|r| r.smaller_index);
        self.reads_update(|r| {
            r.reviewing = false;
            r.show_script = false;
            r.action_error = None;
            r.smaller_index = false;
        });
        // The review with the full index again, for the page's lines.
        if smaller {
            self.reads_plan();
        }
    }

    /// Change… opens the choices; Hide Choices and Cancel close them.
    pub fn reads_toggle_choices(&self) {
        let (open, cores) = self.guide.reads.with_untracked(|r| {
            (
                r.choices.is_some(),
                r.options
                    .cores
                    .or(r.plan.as_ref().map(|p| p.cores_to_use))
                    .map(|c| c.to_string())
                    .unwrap_or_default(),
            )
        });
        if !open {
            self.guide.reads_cores.set(cores);
            let cells = self
                .guide
                .reads
                .with_untracked(|r| r.options.expected_cells);
            self.guide
                .reads_cells_loaded
                .set(cells.map(|n| n.to_string()).unwrap_or_default());
        }
        self.reads_update(|r| {
            r.choices = if open {
                None
            } else {
                Some(Choices {
                    keep_trimmed: r.options.keep_trimmed || r.options.keep_mapping,
                })
            };
            r.reviewing = false;
        });
    }

    pub fn reads_keep_trimmed(&self, keep: bool) {
        self.reads_update(|r| {
            if let Some(c) = r.choices.as_mut() {
                c.keep_trimmed = keep;
            }
        });
    }

    /// Apply: the next review asks with these choices.
    pub fn reads_apply_choices(&self) {
        let typed = self.guide.reads_cores.get_untracked();
        let cores = typed.trim().parse::<u32>().ok();
        let cells = self.guide.reads_cells_loaded.get_untracked();
        let expected_cells = cells.trim().parse::<u32>().ok();
        let single_cell = self.guide.reads.with_untracked(|r| r.single_cell);
        if single_cell
            && !cells.trim().is_empty()
            && expected_cells.is_none_or(|n| !(1..=100_000).contains(&n))
        {
            self.reads_update(|r| {
                r.action_error =
                    Some("Enter a whole number between 1 and 100,000 for Cells loaded.".into())
            });
            return;
        }
        self.reads_update(|r| {
            let keep = r.choices.as_ref().is_some_and(|c| c.keep_trimmed);
            r.options = ReadsOptions {
                cores,
                keep_trimmed: !single_cell && keep,
                keep_mapping: single_cell && keep,
                expected_cells: if single_cell { expected_cells } else { None },
            };
            r.choices = None;
            r.action_error = None;
        });
        self.reads_plan();
    }

    /// An agent's suggested cores, applied: the other choices stay as they
    /// are, Cells loaded and the files kept among them, unless Change… is
    /// open and holds newer ones.
    pub fn reads_use_cores(&self, cores: u32) {
        self.guide.reads_cores.set(cores.to_string());
        if self.guide.reads.with_untracked(|r| r.choices.is_some()) {
            return self.reads_apply_choices();
        }
        self.reads_update(|r| {
            r.options.cores = Some(cores);
            r.action_error = None;
        });
        self.reads_plan();
    }

    /// The review's verb: Set Up and Count, or Count.
    pub fn reads_start(&self) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let (review, allow) = self.guide.reads.with_untracked(|r| {
            (
                r.plan.as_ref().and_then(|p| p.review.clone()),
                r.allow_login_node,
            )
        });
        let Some(review) = review else {
            return;
        };
        if crate::checks::folder().is_some()
            && let Err(why) = crate::checks::may_install(std::path::Path::new(&project))
        {
            self.reads_update(|r| r.action_error = Some(why));
            return;
        }
        super::banners::ask_once();
        self.reads_update(|r| {
            r.sending = true;
            r.action_error = None;
        });
        let started = daemon.call::<ReadsRunState>(Call::StartReads {
            project: project.clone(),
            review,
            allow_scheduler_node: allow,
        });
        let wb = self.clone();
        self.task(async move {
            let started = started.await;
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            let worked = started.is_ok();
            wb.reads_update(|r| {
                r.sending = false;
                match started {
                    Ok(state) => {
                        r.state = Some(state);
                        r.reviewing = false;
                        r.show_script = false;
                        r.stopped_by_you = false;
                        r.continued_from = None;
                        r.smaller_index = false;
                        r.cleanup = None;
                        r.cleanup_asked = false;
                    }
                    Err(err) => r.action_error = Some(format!("{err:#}")),
                }
            });
            if worked {
                wb.reads_follow();
            }
        });
    }

    /// Stop, once asked in the footer's row.
    pub fn reads_stop(&self) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let at = self.guide.reads.with_untracked(|r| {
            r.state
                .as_ref()
                .and_then(words::current)
                .map(|(_, s)| s.name.clone())
        });
        self.reads_update(|r| {
            r.stop_asked = false;
            r.sending = true;
            r.action_error = None;
        });
        let stopped = daemon.call::<ReadsRunState>(Call::StopReads {
            project: project.clone(),
        });
        let wb = self.clone();
        self.task(async move {
            let stopped = stopped.await;
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            wb.reads_update(|r| {
                r.sending = false;
                match stopped {
                    Ok(state) => {
                        r.state = Some(state);
                        r.stopped_by_you = true;
                        r.stopped_at = at;
                        r.continued_from = None;
                    }
                    Err(err) => r.action_error = Some(format!("{err:#}")),
                }
            });
            wb.reads_maybe_cleanup();
        });
    }

    /// Continue Counting: the same reviewed run again; finished samples are
    /// skipped.
    pub fn reads_continue(&self) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let before = self
            .guide
            .reads
            .with_untracked(|r| r.state.as_ref().map_or(0, |s| s.completed_samples));
        self.reads_update(|r| {
            r.sending = true;
            r.action_error = None;
        });
        let continued = daemon.call::<ReadsRunState>(Call::ContinueReads {
            project: project.clone(),
        });
        let wb = self.clone();
        self.task(async move {
            let continued = continued.await;
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            let worked = continued.is_ok();
            wb.reads_update(|r| {
                r.sending = false;
                match continued {
                    Ok(state) => {
                        r.state = Some(state);
                        r.stopped_by_you = false;
                        r.stopped_at = None;
                        r.continued_from = Some(before);
                        r.handed_over = false;
                        r.cleanup = None;
                        r.cleanup_asked = false;
                        r.leave_out_asked = None;
                    }
                    Err(err) => r.action_error = Some(format!("{err:#}")),
                }
            });
            if worked {
                wb.reads_follow();
            }
        });
    }

    /// Reads the count's state while it runs, then hands the counts on.
    /// One station of the quick count's small map, for its popup (Q1181):
    /// as [`Workbench::pipeline_station`], from the quick count's own call.
    pub fn reads_station(&self, station: String, fresh: bool) {
        let ui = self.pipeline_map.ui;
        if fresh {
            ui.detail.set(None);
        }
        if let Some(made_up) = crate::quick::checks::station_detail(&station) {
            ui.detail.set(Some(Ok(made_up)));
            return;
        }
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let ask = daemon.call::<sandhill_proto::PipelineStationDetail>(Call::ReadsStation {
            project,
            station: station.clone(),
        });
        self.task(async move {
            let answer = ask
                .await
                .map_err(|err| format!("This step's samples couldn't be read: {err:#}"));
            if ui
                .popup
                .get_untracked()
                .is_some_and(|(_, open)| open == station)
            {
                ui.detail.set(Some(answer));
            }
        });
    }

    pub fn reads_follow(&self) {
        if self.guide.reads.with_untracked(|r| r.following) {
            return;
        }
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        self.reads_update(|r| r.following = true);
        let wb = self.clone();
        self.task(async move {
            loop {
                timer(FOLLOW).await;
                if wb.project_path().as_deref() != Some(&project) {
                    return;
                }
                let state = daemon
                    .call::<ReadsRunState>(Call::ReadsState {
                        project: project.clone(),
                    })
                    .await;
                if wb.project_path().as_deref() != Some(&project) {
                    return;
                }
                let (running, counts, in_use) = match &state {
                    Ok(s) => (
                        words::running(s.stage),
                        super::state_has_counts(s),
                        s.counts_in_use,
                    ),
                    Err(_) => (false, false, false),
                };
                wb.reads_update(|r| match state {
                    Ok(state) => {
                        r.state = Some(state);
                        r.state_error = None;
                    }
                    Err(err) => r.state_error = Some(format!("{err:#}")),
                });
                // A station's popup open on the small map: its rows again.
                if let Some((crate::quick::guided::reads::metro::Where::Quick, station)) =
                    wb.pipeline_map.ui.popup.get_untracked()
                {
                    wb.reads_station(station, false);
                }
                if !running {
                    wb.reads_update(|r| {
                        r.following = false;
                        r.stop_asked = false;
                    });
                    wb.reads_maybe_cleanup();
                    let single_cell = wb.guide.reads.with_untracked(|r| r.single_cell);
                    if counts && (single_cell || in_use) {
                        wb.reads_counts_ready();
                    } else if counts {
                        // Made beside the full pipeline's counts.
                        wb.reads_read_quality();
                    }
                    if counts && !single_cell {
                        wb.reads_compare();
                    }
                    return;
                }
            }
        });
    }

    /// The counts are made: the record again, then the table into the
    /// session, so Your samples opens on it.
    pub fn reads_counts_ready(&self) {
        if self.guide.reads.with_untracked(|r| r.handed_over) {
            return;
        }
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        self.reads_update(|r| r.handed_over = true);
        let read = daemon.call::<GuidedAnalysis>(Call::GuidedRead {
            project: project.clone(),
        });
        let wb = self.clone();
        self.task(async move {
            let read = read.await;
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            let single_cell = wb.guide.reads.with_untracked(|r| r.single_cell);
            wb.sc_load_record(read);
            if single_cell {
                wb.sc_maybe_read();
                return;
            }
            let session = wb.with_quick_untracked(|q| q.loaded_in.clone()).flatten();
            if let Some(session) = session {
                // As at a project's start: the Guide stays in front with
                // the finished step; the table is one click away.
                wb.quick_load(session, crate::quick::TableLoad::All);
            }
        });
    }

    /// Show Log: the count's job in Jobs.
    pub fn reads_show_log(&self) {
        let Some(daemon) = self.daemon() else {
            return;
        };
        let Some(id) = self
            .guide
            .reads
            .with_untracked(|r| r.state.as_ref().and_then(|s| s.terminal.clone()))
        else {
            return;
        };
        let listed = daemon.call::<Vec<TerminalInfo>>(Call::ListTerminals);
        let wb = self.clone();
        self.task(async move {
            if let Ok(list) = listed.await
                && let Some(info) = list.into_iter().find(|t| t.id == id)
            {
                wb.bottom.jobs.show_started(&wb, info);
            }
        });
    }

    // ---- Your reads -----------------------------------------------------

    /// Saves Your reads' changed selection, before counting starts.
    /// Bulk RNA-seq's and ATAC-seq's files named `_1` and `_2` whose ends
    /// differ (Q1172), asked of the daemon that reads them.
    pub(crate) fn reads_check_ends(&self, selection: &ReadsSelection) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let call = daemon.call::<Vec<(String, String)>>(Call::ReadsEndsDiffer {
            samples: selection.samples.clone(),
        });
        let wb = self.clone();
        self.task(async move {
            let ends = call.await.unwrap_or_default();
            if wb.project_path().as_deref() == Some(&project) {
                wb.reads_update(|r| r.ends_differ = ends);
            }
        });
    }

    /// Read As Two Samples: each flagged sample's `_1` and `_2` files as
    /// two single-end samples. Bulk RNA-seq saves the samples; a peaks
    /// Guide guesses their groups again, to confirm.
    pub fn reads_read_as_two(&self) {
        let split: Vec<String> = self
            .guide
            .reads
            .with_untracked(|r| r.ends_differ.iter().map(|(n, _)| n.clone()).collect());
        if split.is_empty() {
            return;
        }
        if self.guide.reads.with_untracked(|r| r.atac.draft.is_some()) {
            self.atac_read_as_two(&split);
            return;
        }
        let Some(selection) = self
            .reads_analysis()
            .and_then(|a| a.reads.map(|r| r.selection))
        else {
            return;
        };
        self.reads_update(|r| r.ends_differ.clear());
        self.reads_save(super::atac::read_as_two(&selection, &split));
    }

    pub fn reads_save(&self, selection: ReadsSelection) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        self.reads_update(|r| {
            r.saving = true;
            r.save_error = None;
        });
        let saved = daemon.call_in_order::<GuidedAnalysis>(Call::SaveReads {
            project: project.clone(),
            selection,
        });
        let wb = self.clone();
        self.task(async move {
            let saved = saved.await;
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            match saved {
                Ok(analysis) => {
                    // A change while the quick check asked starts again from
                    // the review (`run::reset_selection`): the count's state
                    // and its review are read again.
                    let reset = wb.guide.reads.with_untracked(|r| {
                        !r.single_cell && r.state.as_ref().is_some_and(words::started_state)
                    });
                    wb.reads_update(|r| {
                        r.saving = false;
                        r.renaming = None;
                        r.plan = None;
                        r.reviewing = false;
                        r.reference_picker = None;
                        if r.single_cell {
                            r.state = None;
                        }
                    });
                    wb.sc_load_record(Ok(analysis));
                    if reset {
                        wb.reads_refresh_state();
                    }
                }
                Err(err) => wb.reads_update(|r| {
                    r.saving = false;
                    r.save_error = Some(format!("{err:#}"));
                }),
            }
        });
    }

    pub(super) fn reads_edit(&self, f: impl FnOnce(&mut ReadsSelection)) {
        if self.is_peaks() {
            self.atac_edit_reads(f);
            return;
        }
        let Some(mut selection) = self.reads_selection() else {
            return;
        };
        f(&mut selection);
        self.reads_save(selection);
    }

    pub fn reads_set_organism(&self, organism: ReadsOrganism) {
        if self
            .reads_selection()
            .is_some_and(|s| s.organism == organism)
        {
            return;
        }
        self.reads_edit(|s| {
            s.organism = organism;
            s.reference = None;
        });
    }

    /// A row's tick, or the header's for all.
    pub fn reads_tick(&self, row: Option<usize>, on: bool) {
        self.reads_edit(|s| match row {
            Some(ix) => {
                if let Some(sample) = s.samples.get_mut(ix) {
                    sample.included = on;
                }
            }
            None => s.samples.iter_mut().for_each(|x| x.included = on),
        });
    }

    /// A row's ⋯: Change Files… and Rename….
    pub fn reads_row_menu(&self, ix: usize) {
        use nsh_core::element::desktop::{MenuItem, popup_menu};
        let (files, rename) = (self.clone(), self.clone());
        let mut menu = vec![
            MenuItem::new("Change Files…").on_select(move || files.reads_change_files(ix)),
            MenuItem::new("Rename…").on_select(move || rename.reads_rename_start(ix)),
        ];
        if self.guide.reads.with_untracked(|r| r.single_cell) {
            let sample = self.clone();
            menu.push(
                MenuItem::new("Sample Name…").on_select(move || sample.reads_name_start(ix, true)),
            );
            let split = self.clone();
            if self
                .reads_selection()
                .and_then(|s| s.samples.get(ix).cloned())
                .is_some_and(|row| {
                    row.lanes
                        .iter()
                        .map(|lane| lane.run.as_deref())
                        .collect::<std::collections::HashSet<_>>()
                        .len()
                        > 1
                })
            {
                menu.push(
                    MenuItem::new("Split Runs").on_select(move || split.reads_split_runs(ix)),
                );
            }
            let kit = self.clone();
            menu.push(MenuItem::new("Change Kit…").on_select(move || kit.reads_kit_menu(ix)));
        }
        drop(popup_menu(menu));
    }

    /// A row's Experiment menu: the experiments so far, New Experiment…
    /// and Not in an Experiment (`docs/design/experiment-groups-plan.md`,
    /// section 3.1).
    pub fn reads_experiment_menu(&self, ix: usize) {
        use nsh_core::element::desktop::{MenuItem, popup_menu};
        let Some(selection) = self.reads_selection() else {
            return;
        };
        let Some(current) = selection.samples.get(ix).map(|s| s.experiment.clone()) else {
            return;
        };
        let mut menu = Vec::new();
        let mut named: Vec<&str> = Vec::new();
        for name in selection
            .samples
            .iter()
            .filter_map(|s| s.experiment.as_deref())
        {
            if !named.contains(&name) {
                named.push(name);
            }
        }
        for name in &named {
            let (wb, name) = (self.clone(), (*name).to_owned());
            menu.push(
                MenuItem::new(name.as_str())
                    .checked(current.as_deref() == Some(name.as_str()))
                    .on_select(move || wb.reads_set_experiment(ix, Some(name.clone()))),
            );
        }
        if !named.is_empty() {
            menu.push(MenuItem::separator());
        }
        let new = self.clone();
        menu.push(
            MenuItem::new("New Experiment…").on_select(move || new.reads_experiment_name_start(ix)),
        );
        let none = self.clone();
        menu.push(
            MenuItem::new("Not in an Experiment")
                .checked(current.is_none())
                .on_select(move || none.reads_set_experiment(ix, None)),
        );
        drop(popup_menu(menu));
    }

    /// One sample's experiment, saved at once as every Your reads change.
    pub fn reads_set_experiment(&self, ix: usize, experiment: Option<String>) {
        self.reads_update(|r| {
            r.experiments_open = true;
            r.naming_experiment = None;
        });
        self.reads_edit(|s| {
            if let Some(sample) = s.samples.get_mut(ix) {
                sample.experiment = experiment;
            }
        });
    }

    pub fn reads_experiment_name_start(&self, ix: usize) {
        self.guide.reads_text.set(String::new());
        self.reads_update(|r| {
            r.renaming = None;
            r.naming_experiment = Some(ix);
        });
    }

    pub fn reads_experiment_name_cancel(&self) {
        self.reads_update(|r| r.naming_experiment = None);
    }

    pub fn reads_experiment_named(&self) {
        let Some(ix) = self.guide.reads.with_untracked(|r| r.naming_experiment) else {
            return;
        };
        let name = self.guide.reads_text.get_untracked().trim().to_string();
        if name.is_empty() {
            return self.reads_experiment_name_cancel();
        }
        self.reads_set_experiment(ix, Some(name));
    }

    /// Several Experiments… opens the Experiment column and fills it from
    /// the guess, when there is one (folders, the sheet's column, the
    /// names); One Experiment puts every sample back in the one
    /// experiment.
    pub fn reads_several_experiments(&self, several: bool) {
        let Some(selection) = self.reads_selection() else {
            return;
        };
        if !several {
            self.reads_update(|r| {
                r.experiments_open = false;
                r.experiments_from = None;
                r.naming_experiment = None;
            });
            if selection.samples.iter().any(|s| s.experiment.is_some()) {
                self.reads_edit(|s| s.samples.iter_mut().for_each(|x| x.experiment = None));
            }
            return;
        }
        self.reads_update(|r| r.experiments_open = true);
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let guess = daemon.call::<sandhill_proto::ExperimentsGuess>(Call::SuggestExperiments {
            samples: selection.samples.clone(),
            sample_sheet: selection.sample_sheet.clone(),
        });
        let wb = self.clone();
        self.task(async move {
            let Ok(guess) = guess.await else {
                return;
            };
            if wb.project_path().as_deref() != Some(&project) || guess.samples.is_empty() {
                return;
            }
            wb.reads_update(|r| r.experiments_from = guess.from);
            wb.reads_edit(|s| {
                for sample in &mut s.samples {
                    sample.experiment = guess.samples.get(&sample.name).cloned();
                }
            });
        });
    }

    pub(crate) fn reads_fix(&self, action: super::cells::Fix) {
        use super::cells::Fix;
        match action {
            Fix::Kit(name, kit) => self.reads_edit(|selection| {
                if let Some(row) = selection.samples.iter_mut().find(|row| row.name == name) {
                    row.kit = Some(kit);
                }
            }),
            Fix::Swap(name) => self.reads_edit(|selection| {
                if let Some(row) = selection.samples.iter_mut().find(|row| row.name == name) {
                    for lane in &mut row.lanes {
                        if let Some(second) = &mut lane.read2 {
                            std::mem::swap(&mut lane.read1, second);
                        }
                    }
                }
            }),
            Fix::ChooseFiles(name) => {
                if let Some(ix) = self
                    .reads_selection()
                    .and_then(|selection| selection.samples.iter().position(|row| row.name == name))
                {
                    self.reads_change_files(ix);
                }
            }
            Fix::Organism => self.guided_open(sandhill_proto::GuidedStepId::Reads),
            Fix::ReferenceFolder => self.reads_reference_folder(),
            Fix::Transfer(action) => {
                self.reads_transfer_action(super::reference_send::Sender::Count, action)
            }
            Fix::Space => self.reads_free_space(),
            Fix::Server => self.reads_use_server(),
            Fix::RepairTools => {
                crate::welcome::show_page_on(crate::welcome::Page::Ready, &self.host)
            }
            Fix::Decide(sample, decision) => {
                self.reads_fix_call(|project| Call::ResolveReadsCheck {
                    project,
                    sample,
                    decision,
                });
            }
            Fix::LeaveFailed(sample) => {
                self.reads_update(|r| r.leave_out_asked = None);
                self.reads_fix_call(|project| Call::LeaveOutFailedRead { project, sample });
            }
            Fix::PlanCleanup => self.reads_plan_cleanup(false, false),
            Fix::Clean => {
                if let Some(review) = self
                    .guide
                    .reads
                    .with_untracked(|r| r.cleanup.as_ref()?.review.clone())
                {
                    self.reads_fix_call(|project| Call::CleanReads {
                        project,
                        review: Some(review),
                    });
                }
            }
            Fix::CancelCleanup => self.reads_update(|r| {
                if r.single_cell {
                    r.cleanup = None;
                } else {
                    r.cleanup_asked = false;
                }
            }),
            Fix::OpenReads => self.guided_open(sandhill_proto::GuidedStepId::Reads),
            Fix::GoOnAll(names) => self.reads_go_on_all(names),
            Fix::SmallerIndex => {
                self.reads_update(|r| r.smaller_index = true);
                self.reads_review();
            }
            Fix::TryAgain => self.reads_continue(),
            Fix::Review => self.reads_review(),
            Fix::PickLeaveOut => self.reads_pick_leave_out(),
            Fix::CancelAsk => self.reads_update(|r| r.leave_out_asked = None),
            Fix::AskCleanup => {
                if self.guide.reads.with_untracked(|r| r.cleanup.is_some()) {
                    self.reads_update(|r| r.cleanup_asked = true);
                } else {
                    self.reads_plan_cleanup(false, true);
                }
            }
        }
    }

    fn reads_fix_call(&self, call: impl FnOnce(String) -> Call) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        self.reads_update(|r| {
            r.sending = true;
            r.action_error = None;
        });
        let call = call(project.clone());
        let left_out = matches!(call, Call::LeaveOutFailedRead { .. });
        let answer = daemon.call::<ReadsRunState>(call);
        let wb = self.clone();
        self.task(async move {
            let answer = answer.await;
            if wb.project_path().as_deref() != Some(project.as_str()) {
                return;
            }
            let recorded = left_out
                && answer
                    .as_ref()
                    .is_ok_and(|state| !words::running(state.stage));
            wb.reads_answered(answer);
            // Leaving a failed sample out changes the record's count step.
            if recorded {
                wb.reads_read_record();
            }
        });
    }

    /// An answer that is the count's new state: shown, followed while it
    /// runs, and what a stop left behind read for Clean Up.
    fn reads_answered(&self, answer: anyhow::Result<ReadsRunState>) {
        let running = answer
            .as_ref()
            .is_ok_and(|state| words::running(state.stage));
        self.reads_update(|r| {
            r.sending = false;
            match answer {
                Ok(state) => {
                    r.state = Some(state);
                    r.cleanup = None;
                    r.cleanup_asked = false;
                }
                Err(error) => r.action_error = Some(format!("{error:#}")),
            }
        });
        if running {
            self.reads_follow();
        } else {
            self.reads_maybe_cleanup();
        }
    }

    /// The count's state again; once it hasn't started (after a reset),
    /// the review's plan for the page's lines.
    fn reads_refresh_state(&self) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let state = daemon.call::<ReadsRunState>(Call::ReadsState {
            project: project.clone(),
        });
        let wb = self.clone();
        self.task(async move {
            let state = state.await;
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            let not_started = state.as_ref().is_ok_and(|s| !words::started_state(s));
            wb.reads_update(|r| match state {
                Ok(state) => {
                    r.state = Some(state);
                    r.state_error = None;
                    r.cleanup = None;
                    r.cleanup_asked = false;
                }
                Err(err) => r.state_error = Some(format!("{err:#}")),
            });
            if not_started {
                wb.reads_plan();
            }
        });
    }

    /// The record again (a sample left out, a selection reset), so the
    /// rail and the steps after Count the reads follow it.
    fn reads_read_record(&self) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let read = daemon.call::<GuidedAnalysis>(Call::GuidedRead {
            project: project.clone(),
        });
        let wb = self.clone();
        self.task(async move {
            let read = read.await;
            if wb.project_path().as_deref() == Some(&project) {
                wb.sc_load_record(read);
            }
        });
    }

    /// Go On for every sample the quick check asked about (the reads may
    /// not be the organism chosen, and the person goes on anyway): one
    /// answer each; the last starts the rest of the count.
    fn reads_go_on_all(&self, names: Vec<String>) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        self.reads_update(|r| {
            r.sending = true;
            r.action_error = None;
        });
        let wb = self.clone();
        self.task(async move {
            let mut last = None;
            for sample in names {
                let answer = daemon
                    .call::<ReadsRunState>(Call::ResolveReadsCheck {
                        project: project.clone(),
                        sample,
                        decision: sandhill_proto::ReadsCheckDecision::GoOn,
                    })
                    .await;
                let failed = answer.is_err();
                last = Some(answer);
                if failed {
                    break;
                }
            }
            if wb.project_path().as_deref() != Some(project.as_str()) {
                return;
            }
            match last {
                Some(answer) => wb.reads_answered(answer),
                None => wb.reads_update(|r| r.sending = false),
            }
        });
    }

    /// Leave Out a Sample…: a menu when there's a choice, then the question in its row.
    fn reads_pick_leave_out(&self) {
        use nsh_core::element::desktop::{MenuItem, popup_menu};
        let names: Vec<String> = self.guide.reads.with_untracked(|r| {
            r.state.as_ref().map_or_else(Vec::new, |state| {
                super::failures::leave_out_names(state)
                    .into_iter()
                    .map(str::to_owned)
                    .collect()
            })
        });
        match names.as_slice() {
            [] => {}
            [one] => {
                let one = one.clone();
                self.reads_update(|r| r.leave_out_asked = Some(one));
            }
            many => {
                let items = many
                    .iter()
                    .map(|name| {
                        let wb = self.clone();
                        let name = name.clone();
                        MenuItem::new(name.clone()).on_select(move || {
                            wb.reads_update(|r| r.leave_out_asked = Some(name.clone()))
                        })
                    })
                    .collect();
                drop(popup_menu(items));
            }
        }
    }

    /// What a stop or failure left behind, read so the page can say it
    /// (the quick count's Clean Up line); quiet if it can't be read.
    pub fn reads_maybe_cleanup(&self) {
        let wanted = self.guide.reads.with_untracked(|r| {
            !r.single_cell
                && r.cleanup.is_none()
                && r.state
                    .as_ref()
                    .is_some_and(|s| !words::running(s.stage) && s.temporary_bytes > 0)
        });
        if wanted {
            self.reads_plan_cleanup(true, false);
        }
    }

    /// Clean Up's plan: what is deleted, by sample. `quiet`: read for the
    /// line, an error isn't shown; `ask`: the question goes in its row.
    fn reads_plan_cleanup(&self, quiet: bool, ask: bool) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let plan = daemon.call::<ReadsCleanupPlan>(Call::PlanCleanReads {
            project: project.clone(),
        });
        let wb = self.clone();
        self.task(async move {
            let result = plan.await;
            if wb.project_path().as_deref() != Some(project.as_str()) {
                return;
            }
            wb.reads_update(|r| match result {
                Ok(cleanup) => {
                    r.cleanup = Some(cleanup);
                    r.cleanup_asked |= ask;
                }
                Err(error) if !quiet => r.action_error = Some(format!("{error:#}")),
                Err(_) => {}
            });
        });
    }

    fn reads_kit_menu(&self, ix: usize) {
        use nsh_core::element::desktop::{MenuItem, popup_menu};
        let items = ReadsKit::ALL.into_iter().map(|kit| {
            let wb = self.clone();
            MenuItem::new(kit.label()).on_select(move || {
                wb.reads_edit(|s| {
                    if let Some(row) = s.samples.get_mut(ix) {
                        row.kit = Some(kit);
                    }
                })
            })
        });
        let wb = self.clone();
        let auto = MenuItem::new("Find the Kit from the Reads").on_select(move || {
            wb.reads_edit(|s| {
                if let Some(row) = s.samples.get_mut(ix) {
                    row.kit = None;
                }
            })
        });
        drop(popup_menu(std::iter::once(auto).chain(items).collect()));
    }

    fn reads_split_runs(&self, ix: usize) {
        self.reads_edit(|selection| {
            let Some(sample) = selection.samples.get(ix).cloned() else {
                return;
            };
            let mut runs = std::collections::BTreeMap::new();
            for lane in &sample.lanes {
                runs.entry(lane.run.as_deref())
                    .or_insert_with(Vec::new)
                    .push(lane.clone());
            }
            if runs.len() <= 1 {
                return;
            }
            let mut used: std::collections::HashSet<_> = selection
                .samples
                .iter()
                .map(|row| row.name.to_ascii_lowercase())
                .collect();
            let mut suffix = 0;
            let rows = runs
                .into_values()
                .map(|lanes| {
                    let name = loop {
                        suffix += 1;
                        let candidate = format!("{}-run{suffix}", sample.name);
                        if used.insert(candidate.to_ascii_lowercase()) {
                            break candidate;
                        }
                    };
                    sandhill_proto::ReadsSample {
                        name,
                        lanes,
                        ..sample.clone()
                    }
                })
                .collect::<Vec<_>>();
            selection.samples.splice(ix..=ix, rows);
        });
    }

    pub fn reads_rename_start(&self, ix: usize) {
        self.reads_name_start(ix, false);
    }

    fn reads_name_start(&self, ix: usize, sample_name: bool) {
        let Some(name) = self.reads_selection().and_then(|s| {
            s.samples.get(ix).map(|row| {
                if sample_name {
                    row.sample_name().to_owned()
                } else {
                    row.name.clone()
                }
            })
        }) else {
            return;
        };
        self.guide.reads_text.set(name);
        self.reads_update(|r| r.renaming = Some((ix, sample_name)));
    }

    pub fn reads_rename_cancel(&self) {
        self.reads_update(|r| r.renaming = None);
    }

    pub fn reads_rename_done(&self) {
        let Some((ix, sample_name)) = self.guide.reads.with_untracked(|r| r.renaming) else {
            return;
        };
        let name = self.guide.reads_text.get_untracked().trim().to_string();
        if name.is_empty() && !sample_name {
            return self.reads_rename_cancel();
        }
        self.reads_edit(|s| {
            if let Some(sample) = s.samples.get_mut(ix) {
                if sample_name {
                    sample.sample_name = (!name.is_empty()).then_some(name);
                } else {
                    sample.name = name;
                }
            }
        });
    }

    /// Change Files…: the files the person picks become the sample's: one
    /// file is single-end, two a pair, more a pair per lane in name order.
    pub fn reads_change_files(&self, ix: usize) {
        let local = self.host == sandhill_link::LOCAL;
        let single_cell = self.guide.reads.with_untracked(|r| r.single_cell);
        let wb = self.clone();
        if local {
            let picked = crate::checks::pick_paths(
                nsh_core::file_dialog::OpenDialog::files()
                    .multiple(true)
                    .button_label("Use These Files"),
            );
            self.task(async move {
                if let Ok(Some(paths)) = picked.await {
                    let paths: Vec<String> = paths
                        .into_iter()
                        .map(|p| p.to_string_lossy().into_owned())
                        .collect();
                    wb.reads_set_files(ix, paths);
                }
            });
        } else {
            self.reads_pick_on_server(
                "Choose Read 1".into(),
                is_fastq,
                std::rc::Rc::new(move |first: String| {
                    let again = wb.clone();
                    let first2 = first.clone();
                    wb.reads_pick_on_server(
                        if single_cell {
                            "Choose Read 2"
                        } else {
                            "Choose Read 2, or Cancel for single-end reads"
                        }
                        .into(),
                        is_fastq,
                        std::rc::Rc::new(move |second: String| {
                            again.reads_set_files(ix, vec![first2.clone(), second])
                        }),
                        (!single_cell).then(|| {
                            std::rc::Rc::new({
                                let wb = wb.clone();
                                move || wb.reads_set_files(ix, vec![first.clone()])
                            }) as std::rc::Rc<dyn Fn()>
                        }),
                    );
                }),
                None,
            );
        }
    }

    fn reads_set_files(&self, ix: usize, mut paths: Vec<String>) {
        paths.retain(|p| is_fastq(p));
        if paths.is_empty() {
            self.reads_update(|r| {
                r.save_error = Some("Choose FASTQ files: .fastq.gz, .fq.gz, .fastq or .fq.".into())
            });
            return;
        }
        let lanes = lanes_of(paths);
        self.reads_edit(|s| {
            if let Some(sample) = s.samples.get_mut(ix) {
                sample.lanes = lanes;
                sample.included = true;
            }
        });
    }

    /// Sandhill's chooser for a file on the server, as Locate… uses.
    pub(super) fn reads_pick_on_server(
        &self,
        title: String,
        accepts: fn(&str) -> bool,
        done: std::rc::Rc<dyn Fn(String)>,
        cancelled: Option<std::rc::Rc<dyn Fn()>>,
    ) {
        let Some(daemon) = self.daemon() else {
            return;
        };
        let start = self
            .reads_selection()
            .as_ref()
            .and_then(words::common_folder);
        let chooser = self.guide.chooser;
        let dialog = crate::welcome::folder_dialog::FolderDialog::new(
            daemon,
            title,
            "Choose".into(),
            start,
            Vec::new(),
            std::rc::Rc::new(move |picked: Option<String>| {
                chooser.set(None);
                match picked {
                    Some(path) => done(path),
                    None => {
                        if let Some(c) = &cancelled {
                            c();
                        }
                    }
                }
            }),
        )
        .files(accepts, false);
        chooser.set(Some(dialog));
    }

    /// Choose a Sample Sheet… or Choose Another…: a conditions sheet goes
    /// to Your samples; an nf-core sheet is used as written.
    pub fn reads_choose_sheet(&self) {
        let wb = self.clone();
        if self.host == sandhill_link::LOCAL {
            let picked = crate::checks::pick_paths(
                nsh_core::file_dialog::OpenDialog::files().button_label("Choose"),
            );
            self.task(async move {
                if let Ok(Some(paths)) = picked.await
                    && let Some(path) = paths.into_iter().next()
                {
                    wb.reads_take_sheet(path.to_string_lossy().into_owned());
                }
            });
        } else {
            self.reads_pick_on_server(
                "Choose a Sample Sheet".into(),
                crate::welcome::start_analysis::is_table,
                std::rc::Rc::new(move |path: String| wb.reads_take_sheet(path)),
                None,
            );
        }
    }

    fn reads_take_sheet(&self, path: String) {
        if self.is_peaks() {
            self.atac_take_sheet(path);
            return;
        }
        let Some(daemon) = self.daemon() else {
            return;
        };
        if !crate::welcome::start_analysis::is_table(&path) {
            self.reads_update(|r| {
                r.save_error =
                    Some("Choose a table: CSV, TSV, text or Excel, gzipped or not.".into())
            });
            return;
        }
        let single_cell = self.guide.reads.with_untracked(|r| r.single_cell);
        let read = daemon.call::<ReadsSheet>(Call::ReadReadsSheet {
            path: path.clone(),
            single_cell,
        });
        let wb = self.clone();
        self.task(async move {
            match read.await {
                Ok(ReadsSheet::NfCore { samples }) => {
                    wb.reads_update(|r| r.confirmed.clear());
                    wb.reads_edit(|s| {
                        s.samples = samples;
                        s.sample_sheet = single_cell.then_some(path);
                    });
                }
                Ok(ReadsSheet::Conditions { .. }) => {
                    wb.reads_update(|r| r.confirmed.clear());
                    wb.reads_edit(|s| s.sample_sheet = Some(path));
                }
                Err(err) => wb.reads_update(|r| r.save_error = Some(format!("{err:#}"))),
            }
        });
    }

    /// Confirms a sheet's guess, or all of them; once none is left, the
    /// sheet's columns become Your samples' factors.
    pub fn reads_confirm(&self, name: Option<String>) {
        let Some(selection) = self.reads_selection() else {
            return;
        };
        self.reads_update(|r| {
            let Some(m) = r.matching(&selection.samples) else {
                return;
            };
            match name {
                Some(name) => {
                    if !r.confirmed.contains(&name) {
                        r.confirmed.push(name);
                    }
                }
                None => {
                    for (sheet, _) in m.guesses {
                        if !r.confirmed.contains(&sheet) {
                            r.confirmed.push(sheet);
                        }
                    }
                }
            }
        });
    }

    /// Your reads' Continue: the sheet's columns go to Your samples as
    /// factors, then Count the reads opens.
    pub fn reads_continue_from_reads(&self) {
        if self.is_peaks() {
            if self.atac_groups_ready() {
                self.guided_open(sandhill_proto::GuidedStepId::FindPeaks);
            }
            return;
        }
        if let Some(factors) = self.reads_sheet_factors() {
            let told = self
                .with_quick_untracked(|q| {
                    q.card
                        .factors
                        .as_ref()
                        .is_some_and(|f| f.from == QuickFrom::Told)
                })
                .unwrap_or(false);
            if !told {
                self.update_quick(|q| q.card.factors = Some(Known::told(factors)));
                self.quick_save_card();
            }
        }
        self.guided_open_next(sandhill_proto::GuidedStepId::Reads);
    }

    /// A conditions sheet's columns as factors of the samples it matched.
    fn reads_sheet_factors(&self) -> Option<Vec<QuickFactor>> {
        let selection = self.reads_selection()?;
        self.guide.reads.with_untracked(|r| {
            let Some(Ok(ReadsSheet::Conditions {
                samples,
                columns,
                rows,
            })) = &r.sheet
            else {
                return None;
            };
            let m = r.matching(&selection.samples)?;
            let to_sample = |name: &str| {
                m.exact
                    .iter()
                    .chain(m.guesses.iter().filter(|(n, _)| r.confirmed.contains(n)))
                    .find(|(n, _)| n == name)
                    .map(|(_, s)| s.clone())
            };
            // A sheet's Experiment, Project or Sample_Project column names
            // the experiments, not a condition to compare
            // (`docs/design/experiment-groups-plan.md`, section 3.1).
            let experiment_column = |name: &str| {
                matches!(
                    name.trim().to_ascii_lowercase().as_str(),
                    "experiment" | "project" | "sample_project"
                )
            };
            let factors: Vec<QuickFactor> = columns
                .iter()
                .enumerate()
                .filter(|(_, column)| !experiment_column(column))
                .map(|(col, column)| {
                    QuickFactor::from_pairs(
                        column.clone(),
                        samples
                            .iter()
                            .zip(rows)
                            .filter_map(|(name, values)| {
                                Some((to_sample(name)?, values.get(col)?.clone()))
                            })
                            .filter(|(_, level)| !level.trim().is_empty())
                            .collect(),
                    )
                })
                .filter(|f| !f.assignments.is_empty())
                .collect();
            (!factors.is_empty()).then_some(factors)
        })
    }

    /// Change… the reference folder: the device's own chooser, then the
    /// review again.
    pub fn reads_reference_folder(&self) {
        let wb = self.clone();
        let chosen = move |path: String| {
            let Some(daemon) = wb.daemon() else {
                return;
            };
            let set = daemon
                .call::<ReadsReferences>(Call::SetReadsReferenceFolder { folder: Some(path) });
            let again = wb.clone();
            wb.task(async move {
                match set.await {
                    Ok(_) if again.guide.reads.with_untracked(|r| r.single_cell) => {
                        again.reads_review()
                    }
                    Ok(_) => again.reads_plan(),
                    Err(err) => again.reads_update(|r| r.action_error = Some(format!("{err:#}"))),
                }
            });
        };
        self.pick_device_folder("Keep References Here", "Keep References", chosen);
    }

    /// A folder on the analysis's device: the Mac's open panel, its
    /// button `mac`, or on a server Sandhill's own chooser, titled `title`
    /// "on" the server; `chosen` gets its path.
    pub(crate) fn pick_device_folder(
        &self,
        mac: &str,
        title: &str,
        chosen: impl Fn(String) + 'static,
    ) {
        if self.host == sandhill_link::LOCAL {
            let picked = crate::checks::pick_paths(
                nsh_core::file_dialog::OpenDialog::folders().button_label(mac),
            );
            self.task(async move {
                if let Ok(Some(paths)) = picked.await
                    && let Some(path) = paths.into_iter().next()
                {
                    chosen(path.to_string_lossy().into_owned());
                }
            });
        } else {
            let Some(daemon) = self.daemon() else {
                return;
            };
            let chooser = self.guide.chooser;
            let dialog = crate::welcome::folder_dialog::FolderDialog::new(
                daemon,
                format!("{title} on {}", crate::welcome::host_label(&self.host)),
                "Choose".into(),
                None,
                Vec::new(),
                std::rc::Rc::new(move |picked: Option<String>| {
                    chooser.set(None);
                    if let Some(path) = picked {
                        chosen(path);
                    }
                }),
            );
            chooser.set(Some(dialog));
        }
    }

    /// Use a Server…: Connect to Server, in Welcome (stage 4 of
    /// `docs/design/done/welcome-back-plan.md`, as before 2026-12-01).
    pub fn reads_use_server(&self) {
        crate::welcome::ask_server();
    }

    /// A single-sample ATAC result's Start an Analysis…, and the Guide's
    /// Start Again: Welcome on Start an Analysis, on the analysis's device
    /// (stage 4 of `docs/design/done/welcome-back-plan.md`).
    pub fn guide_start_an_analysis(&self) {
        crate::welcome::start_an_analysis(&self.host);
    }

    /// Free Up Space: the device's Resources and Storage.
    pub fn reads_free_space(&self) {
        crate::welcome::show_device_resources(&self.host);
    }

    /// Open Table: the count table in the data explorer once it is read,
    /// else the file.
    pub fn reads_open_table(&self, name: &str) {
        if name == "gene_counts"
            && let Some(table) = self.guided_counts()
        {
            return self.guided_view_table(table.name);
        }
        self.open_file(format!("results/reads/{name}.tsv"));
    }
}

/// A FASTQ file's name, as Your reads takes it.
pub fn is_fastq(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    [".fastq.gz", ".fq.gz", ".fastq", ".fq"]
        .iter()
        .any(|end| lower.ends_with(end))
}

/// Picked files as lanes: one file single-end, else pairs in name order.
pub fn lanes_of(mut paths: Vec<String>) -> Vec<ReadsLane> {
    paths.sort();
    let file = |path: String| ReadsFile { path, bytes: 0 };
    if paths.len() == 1 {
        return vec![ReadsLane {
            lane: String::new(),
            run: None,
            read1: file(paths.remove(0)),
            read2: None,
        }];
    }
    let mut lanes = Vec::new();
    let mut it = paths.into_iter();
    let mut n = 0;
    while let Some(first) = it.next() {
        n += 1;
        let second = it.next();
        lanes.push(ReadsLane {
            lane: if n == 1 {
                String::new()
            } else {
                format!("L{n:03}")
            },
            run: None,
            read1: file(first),
            read2: second.map(file),
        });
    }
    lanes
}
