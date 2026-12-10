//! The full pipeline on the workbench: reading where the run is, the
//! review, Start, Stop, Continue Counting, Leave Out a Sample…, the deletes
//! asked in their rows, following the job, and handing its table to Your
//! samples (`docs/protocol.md`, The full pipeline). Work a button starts
//! runs under the window's owner (`Workbench::task`), so it finishes
//! whatever is drawn meanwhile.

use std::time::Duration;

use nsh_core::prelude::*;
use sandhill_proto::{
    Call, FileText, GuidedAnalysis, PIPELINE_COUNTS, PipelineDeleteKind, PipelineDeletePlan,
    PipelineOptions, PipelinePlan, PipelineRunState, PipelineSampleStage, PipelineStationDetail,
    PipelineWorkFolders, ReadsQuality, TerminalInfo,
};

use super::{Asking, PipelineGuide, Way, words};
use crate::workbench::Workbench;

/// How often the run's state is read while it runs or deletes.
const FOLLOW: Duration = Duration::from_secs(2);

/// Now, in Unix seconds.
pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

impl Workbench {
    fn pipeline_update(&self, f: impl FnOnce(&mut PipelineGuide)) {
        self.guide.reads.update(|r| f(&mut r.pipeline));
    }

    fn pipeline_untracked<T>(&self, f: impl FnOnce(&PipelineGuide) -> T) -> T {
        self.guide.reads.with_untracked(|r| f(&r.pipeline))
    }

    /// The record was read: where the full pipeline is, and its Read
    /// quality when its counts wait beside a quick count's.
    pub fn pipeline_open(&self, analysis: &GuidedAnalysis) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let state = daemon.call::<PipelineRunState>(Call::PipelineState {
            project: project.clone(),
        });
        let counted_in_record = analysis.reads_counts() == Some(PIPELINE_COUNTS);
        let atac = analysis.kind.peaks();
        let atac_finished = analysis
            .reads
            .as_ref()
            .is_some_and(|reads| reads.pipeline.is_some());
        let wb = self.clone();
        self.task(async move {
            let state = state.await;
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            let running = state.as_ref().is_ok_and(needs_follow);
            let ready = state.as_ref().is_ok_and(|s| {
                if atac {
                    s.stage == sandhill_proto::PipelineStage::Done && !atac_finished
                } else {
                    s.counts.is_some() && s.counts_in_use && !counted_in_record
                }
            });
            let beside = state
                .as_ref()
                .is_ok_and(|s| s.counts.is_some() && !s.counts_in_use);
            let made = state.as_ref().is_ok_and(|s| s.counts.is_some());
            wb.pipeline_update(|g| match state {
                Ok(state) => {
                    g.state = Some(state);
                    g.state_error = None;
                }
                Err(err) => g.state_error = Some(format!("{err:#}")),
            });
            if running {
                wb.pipeline_follow();
            }
            if ready {
                wb.pipeline_counts_ready();
            }
            if atac {
                if !running {
                    wb.atac_read_quality();
                }
            } else if beside {
                wb.pipeline_read_quality();
            }
            if made && !atac {
                wb.reads_compare();
            }
        });
    }

    /// The full pipeline's Read quality, for the pills when its counts
    /// aren't the analysis's.
    pub fn pipeline_read_quality(&self) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let read = daemon.call::<Option<ReadsQuality>>(Call::PipelineQuality {
            project: project.clone(),
        });
        let wb = self.clone();
        self.task(async move {
            let read = read.await;
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            if let Ok(quality) = read {
                wb.pipeline_update(|g| g.quality = quality);
            }
        });
    }

    /// Use the Full Pipeline…, Use the Quick Count, Also Run the Full
    /// Pipeline… and the pills: the page switches, and its review is read.
    pub fn reads_set_way(&self, way: Way) {
        self.guide.reads.update(|r| {
            r.way = Some(way);
            r.reviewing = false;
            r.choices = None;
            r.pipeline.reviewing = false;
            r.pipeline.choices = false;
            r.pipeline.action_error = None;
        });
        let (plan_missing, started) = self.guide.reads.with_untracked(|r| match way {
            Way::Pipeline => (r.pipeline.plan.is_none(), r.pipeline.started()),
            Way::Quick => (r.plan.is_none(), r.started()),
        });
        if plan_missing && !started {
            match way {
                Way::Pipeline => self.pipeline_plan(),
                Way::Quick => self.reads_plan(),
            }
        }
    }

    /// Reads the review's plan with Change…'s options, and where work
    /// folders go on this server.
    pub fn pipeline_plan(&self) {
        if self.is_peaks() && !self.atac_groups_ready() {
            return;
        }
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let options = self.pipeline_untracked(|g| g.options.clone());
        self.pipeline_update(|g| {
            g.planning = true;
            g.plan_error = None;
        });
        let plan = daemon.call::<PipelinePlan>(Call::PlanPipeline {
            project: project.clone(),
            options,
        });
        let folders = daemon.call::<PipelineWorkFolders>(Call::PipelineWorkFolder);
        let wb = self.clone();
        self.task(async move {
            let plan = plan.await;
            let folders = folders.await.ok();
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            wb.pipeline_update(|g| {
                g.planning = false;
                g.work_folders = folders;
                match plan {
                    Ok(plan) => {
                        let disk = |purpose| words::disk_of(&plan, purpose).map(|d| d.path.clone());
                        g.work_disk = disk(words::WORK);
                        g.results_disk = disk(words::RESULTS);
                        g.allow_login_node &= plan.scheduler.is_some();
                        g.plan = Some(plan);
                    }
                    Err(err) => g.plan_error = Some(format!("{err:#}")),
                }
            });
        });
    }

    /// Set Up and Count (or Count the Reads): the review, in place.
    pub fn pipeline_review(&self) {
        if self.is_peaks() && !self.atac_groups_ready() {
            return;
        }
        self.pipeline_update(|g| {
            g.reviewing = true;
            g.choices = false;
            g.action_error = None;
        });
        self.pipeline_plan();
    }

    pub fn pipeline_cancel_review(&self) {
        self.pipeline_update(|g| {
            g.reviewing = false;
            g.show_files = false;
            g.action_error = None;
        });
    }

    /// Change… opens the choices; Hide Choices and Cancel close them.
    pub fn pipeline_toggle_choices(&self) {
        let (open, cores) = self.pipeline_untracked(|g| {
            (
                g.choices,
                g.options
                    .cores
                    .or(g.plan.as_ref().map(|p| p.cores_to_use))
                    .map(|c| c.to_string())
                    .unwrap_or_default(),
            )
        });
        if !open {
            self.guide.reads_cores.set(cores);
        }
        self.pipeline_update(|g| {
            g.choices = !open;
            g.reviewing = false;
        });
    }

    /// Apply: the next review asks with these choices.
    pub fn pipeline_apply_choices(&self) {
        let typed = self.guide.reads_cores.get_untracked();
        let cores = typed.trim().parse::<u32>().ok();
        self.pipeline_update(|g| {
            g.options = PipelineOptions {
                cores,
                ..PipelineOptions::default()
            };
            g.choices = false;
        });
        self.pipeline_plan();
    }

    /// The review's verb: Set Up and Count, or Count.
    pub fn pipeline_start(&self) {
        if self.is_peaks() && !self.atac_groups_ready() {
            return;
        }
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let (review, allow) = self.pipeline_untracked(|g| {
            (
                g.plan.as_ref().and_then(|p| p.review.clone()),
                g.allow_login_node,
            )
        });
        let Some(review) = review else {
            return;
        };
        if crate::checks::folder().is_some()
            && let Err(why) = crate::checks::may_install(std::path::Path::new(&project))
        {
            self.pipeline_update(|g| g.action_error = Some(why));
            return;
        }
        super::super::banners::ask_once();
        self.pipeline_update(|g| {
            g.sending = true;
            g.action_error = None;
        });
        let started = daemon.call::<PipelineRunState>(Call::StartPipeline {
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
            wb.pipeline_update(|g| {
                g.sending = false;
                match started {
                    Ok(state) => {
                        g.state = Some(state);
                        g.reviewing = false;
                        g.show_files = false;
                        g.stopped_by_you = false;
                        g.continued = false;
                        g.freed.clear();
                    }
                    Err(err) => g.action_error = Some(format!("{err:#}")),
                }
            });
            if worked {
                wb.guide.reads.update(|r| {
                    r.way = Some(Way::Pipeline);
                    r.atac.quality = None;
                });
                wb.pipeline_follow();
            }
        });
    }

    /// Stop, once asked in the footer's row.
    pub fn pipeline_stop(&self) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        self.pipeline_update(|g| {
            g.stop_asked = false;
            g.sending = true;
            g.action_error = None;
        });
        let stopped = daemon.call::<PipelineRunState>(Call::StopPipeline {
            project: project.clone(),
        });
        let wb = self.clone();
        self.task(async move {
            let stopped = stopped.await;
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            wb.pipeline_update(|g| {
                g.sending = false;
                match stopped {
                    Ok(state) => {
                        g.state = Some(state);
                        g.stopped_by_you = true;
                        g.continued = false;
                    }
                    Err(err) => g.action_error = Some(format!("{err:#}")),
                }
            });
        });
    }

    /// Continue Counting (and Try Again): the same line with `-resume`;
    /// finished steps are reused.
    pub fn pipeline_continue(&self) {
        self.pipeline_resume(false);
    }

    pub fn pipeline_without_group_tracks(&self) {
        self.pipeline_resume(true);
    }

    /// Continue with 200 Bases: MACS3 is told this sample's fragment length.
    pub fn pipeline_with_fragment(&self, sample: String) {
        self.pipeline_resume_with(Some(sample), false, false);
    }

    /// Find the Peaks Again by Sample Size: a CUT&RUN or CUT&Tag run with
    /// too few spike-in reads, run again by each sample's own size.
    pub fn pipeline_by_sample_size(&self) {
        self.pipeline_resume_with(None, false, true);
    }

    fn pipeline_resume(&self, skip_group_tracks: bool) {
        self.pipeline_resume_with(None, skip_group_tracks, false);
    }

    fn pipeline_resume_with(
        &self,
        fragment: Option<String>,
        skip_group_tracks: bool,
        by_size: bool,
    ) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        self.pipeline_update(|g| {
            g.sending = true;
            g.action_error = None;
            g.asking = None;
        });
        let continued = daemon.call::<PipelineRunState>(if by_size {
            Call::FindPeaksBySampleSize {
                project: project.clone(),
            }
        } else if let Some(sample) = fragment {
            Call::ContinuePipelineWithFragmentLength {
                project: project.clone(),
                sample,
            }
        } else if skip_group_tracks {
            Call::ContinuePipelineWithoutGroupTracks {
                project: project.clone(),
            }
        } else {
            Call::ContinuePipeline {
                project: project.clone(),
            }
        });
        let wb = self.clone();
        self.task(async move {
            let continued = continued.await;
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            let worked = continued.is_ok();
            wb.pipeline_update(|g| {
                g.sending = false;
                match continued {
                    Ok(state) => {
                        g.state = Some(state);
                        g.stopped_by_you = false;
                        g.continued = true;
                        g.handed_over = false;
                        g.freed.clear();
                    }
                    Err(err) => g.action_error = Some(format!("{err:#}")),
                }
            });
            if worked {
                wb.guide.reads.update(|r| r.atac.quality = None);
                wb.pipeline_follow();
            }
        });
    }

    /// Reads the run's state while it runs or deletes, then hands the
    /// counts on.
    pub fn pipeline_follow(&self) {
        if self.pipeline_untracked(|g| g.following) {
            return;
        }
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        self.pipeline_update(|g| g.following = true);
        let wb = self.clone();
        self.task(async move {
            loop {
                timer(FOLLOW).await;
                if wb.project_path().as_deref() != Some(&project) {
                    return;
                }
                let state = daemon
                    .call::<PipelineRunState>(Call::PipelineState {
                        project: project.clone(),
                    })
                    .await;
                if wb.project_path().as_deref() != Some(&project) {
                    return;
                }
                let finished_peaks = wb.is_peaks()
                    && state
                        .as_ref()
                        .is_ok_and(|s| s.stage == sandhill_proto::PipelineStage::Done);
                let delete_finished = state.as_ref().is_ok_and(|s| {
                    !deleting(s)
                        && s.work_folder
                            .as_ref()
                            .is_some_and(|w| w.bytes.unwrap_or(0) == 0)
                });
                let (busy, counts, in_use, deleting_now) = match &state {
                    Ok(s) => (
                        needs_follow(s),
                        s.counts.is_some(),
                        s.counts_in_use,
                        deleting(s),
                    ),
                    Err(_) => (false, false, false, false),
                };
                wb.pipeline_update(|g| {
                    let was_deleting = g.state.as_ref().is_some_and(deleting);
                    match state {
                        Ok(state) => {
                            g.state = Some(state);
                            g.state_error = None;
                        }
                        Err(err) => g.state_error = Some(format!("{err:#}")),
                    }
                    // The work folder's delete job ended: say what it freed.
                    if was_deleting && !deleting_now {
                        let bytes = g
                            .delete_plan
                            .as_ref()
                            .filter(|p| p.kind == PipelineDeleteKind::WorkFolder)
                            .map(|p| p.bytes);
                        if let Some(bytes) = bytes.filter(|_| delete_finished) {
                            g.freed.push((PipelineDeleteKind::WorkFolder, bytes));
                            g.delete_plan = None;
                        }
                        g.deleting_since = None;
                    }
                });
                // A station's popup open on the map: its rows again too.
                if let Some((_, station)) = wb.pipeline_map.ui.popup.get_untracked() {
                    wb.pipeline_station(station, false);
                }
                if !busy {
                    wb.pipeline_update(|g| {
                        g.following = false;
                        g.stop_asked = false;
                    });
                    if wb.is_peaks() {
                        wb.atac_read_quality();
                        if finished_peaks {
                            wb.pipeline_counts_ready();
                        }
                    } else if counts && in_use {
                        wb.pipeline_counts_ready();
                    } else if counts {
                        wb.pipeline_read_quality();
                    }
                    if counts && !wb.is_peaks() {
                        wb.reads_compare();
                    }
                    return;
                }
            }
        });
    }

    /// The counts are handed over: the record again, then the table into
    /// the session, so Your samples opens on it.
    pub fn pipeline_counts_ready(&self) {
        if self.pipeline_untracked(|g| g.handed_over) {
            return;
        }
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        self.pipeline_update(|g| g.handed_over = true);
        let read = daemon.call::<GuidedAnalysis>(Call::GuidedRead {
            project: project.clone(),
        });
        let wb = self.clone();
        self.task(async move {
            let read = read.await;
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            wb.sc_load_record(read);
            if wb.is_peaks() {
                // The region counts are the analysis's counts: its R starts
                // now, and loads them as its tables, as at a project's start.
                wb.atac_group_factor();
                if wb.with_quick_untracked(|q| q.loaded_in.is_none()) == Some(true) {
                    wb.quick_start_r();
                    return;
                }
            }
            let session = wb.with_quick_untracked(|q| q.loaded_in.clone()).flatten();
            if let Some(session) = session {
                // As at a project's start: the Guide stays in front with
                // the finished step; the table is one click away.
                wb.quick_load(session, crate::quick::TableLoad::All);
            }
        });
    }

    /// Show Log: the run's job in Jobs.
    pub fn pipeline_show_log(&self) {
        let Some(daemon) = self.daemon() else {
            return;
        };
        let Some(id) =
            self.pipeline_untracked(|g| g.state.as_ref().and_then(|s| s.terminal.clone()))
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

    /// Show the Step's Log: the failed step's own log, kept in the work
    /// folder, in the Viewer.
    pub fn pipeline_step_log(&self, path: String) {
        let Some(daemon) = self.daemon() else {
            return;
        };
        let read = daemon.call::<FileText>(Call::ReadFile { path: path.clone() });
        let wb = self.clone();
        self.task(async move {
            match read.await {
                Ok(file) => {
                    crate::panes::viewer::show_text(
                        &wb,
                        format!("step-log:{path}"),
                        "The step’s log".into(),
                        &file.text,
                    );
                    // Its column shows too, as the Guide's pages open it:
                    // a Log pressed with the right column hidden showed
                    // nothing.
                    wb.layout.open(crate::layout::RightTab::Viewer);
                }
                Err(err) => wb.pipeline_update(|g| g.action_error = Some(format!("{err:#}"))),
            }
        });
    }

    /// A metro map station's samples, for its popup
    /// (`docs/design/metro-map-plan.md`, phase 2): `fresh` (a station just
    /// pressed) empties the rows until the answer; asked again as the run
    /// is followed, the rows stay until the new ones come.
    pub fn pipeline_station(&self, station: String, fresh: bool) {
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
        let ask = daemon.call::<PipelineStationDetail>(Call::PipelineStation {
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

    /// Delete the Alignments… or Delete the Work Folder…: asked in the row,
    /// with what the background program will remove.
    pub fn pipeline_ask_delete(&self, kind: PipelineDeleteKind) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        self.pipeline_update(|g| {
            g.asking = Some(Asking::Delete(kind));
            g.delete_plan = None;
            g.action_error = None;
        });
        let plan = daemon.call::<PipelineDeletePlan>(Call::PlanPipelineDelete {
            project: project.clone(),
            kind,
        });
        let wb = self.clone();
        self.task(async move {
            let plan = plan.await;
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            wb.pipeline_update(|g| match plan {
                Ok(plan) if g.asking == Some(Asking::Delete(kind)) => g.delete_plan = Some(plan),
                Ok(_) => {}
                Err(err) => {
                    g.asking = None;
                    g.action_error = Some(format!("{err:#}"));
                }
            });
        });
    }

    /// Cancel, or Escape, in a row's question.
    pub fn pipeline_cancel_ask(&self) {
        self.pipeline_update(|g| {
            g.asking = None;
            if !g.sending {
                g.delete_plan = None;
            }
        });
    }

    /// The row's red Delete: the alignments go at once, the work folder by
    /// a job of its own.
    pub fn pipeline_delete(&self) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let Some(plan) = self.pipeline_untracked(|g| g.delete_plan.clone()) else {
            return;
        };
        let Some(review) = plan.review.clone() else {
            return;
        };
        self.pipeline_update(|g| {
            g.sending = true;
            g.asking = None;
            g.action_error = None;
        });
        let deleted = daemon.call::<PipelineRunState>(Call::DeletePipelineFiles {
            project: project.clone(),
            review,
        });
        let wb = self.clone();
        self.task(async move {
            let deleted = deleted.await;
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            let follow = deleted.as_ref().is_ok_and(deleting);
            wb.pipeline_update(|g| {
                g.sending = false;
                match deleted {
                    Ok(state) => {
                        if plan.kind == PipelineDeleteKind::Alignments {
                            g.freed.push((PipelineDeleteKind::Alignments, plan.bytes));
                            g.delete_plan = None;
                        } else if deleting(&state) {
                            g.deleting_since = Some(now());
                        } else {
                            g.freed.push((PipelineDeleteKind::WorkFolder, plan.bytes));
                            g.delete_plan = None;
                        }
                        g.state = Some(state);
                    }
                    Err(err) => g.action_error = Some(format!("{err:#}")),
                }
            });
            if follow {
                wb.pipeline_follow();
            }
        });
    }

    /// Leave Out a Sample…: the samples not yet done, the failed ones first;
    /// the one picked is asked about in the row.
    pub fn pipeline_pick_leave_out(&self) {
        use nsh_core::element::desktop::{MenuItem, popup_menu};
        let atac = self.is_peaks();
        let names: Vec<String> = self.guide.reads.with_untracked(|reads| {
            let Some(state) = reads.pipeline.state.as_ref() else {
                return Vec::new();
            };
            if atac && state.stage == sandhill_proto::PipelineStage::Done {
                return if state.counts.is_some() && state.assignment_samples.len() > 1 {
                    reads
                        .atac
                        .quality
                        .iter()
                        .flat_map(|quality| quality.warned_samples())
                        .filter(|name| {
                            state
                                .assignment_samples
                                .iter()
                                .any(|sample| sample == *name)
                        })
                        .map(str::to_owned)
                        .collect()
                } else {
                    Vec::new()
                };
            }
            let mut failed: Vec<String> = state
                .failures
                .iter()
                .filter_map(|f| f.sample.clone())
                .collect();
            failed.dedup();
            let rest: Vec<String> = state
                .samples
                .iter()
                .filter(|s| s.stage != PipelineSampleStage::Done)
                .map(|s| s.name.clone())
                .filter(|n| !failed.contains(n))
                .filter(|n| !state.left_out.iter().any(|l| &l.sample == n))
                .collect();
            failed.into_iter().chain(rest).collect()
        });
        if names.is_empty() {
            return;
        }
        let items = names
            .into_iter()
            .map(|name| {
                let wb = self.clone();
                MenuItem::new(name.clone()).on_select(move || {
                    let name = name.clone();
                    wb.pipeline_update(|g| g.asking = Some(Asking::LeaveOut(name)));
                })
            })
            .collect();
        drop(popup_menu(items));
    }

    /// Leave Out, once asked in the row: Continue Counting goes on without
    /// the sample.
    pub fn pipeline_leave_out(&self) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let Some(Asking::LeaveOut(sample)) = self.pipeline_untracked(|g| g.asking.clone()) else {
            return;
        };
        self.pipeline_update(|g| {
            g.sending = true;
            g.asking = None;
            g.action_error = None;
        });
        let left = daemon.call::<PipelineRunState>(Call::LeaveOutPipelineSample {
            project: project.clone(),
            sample,
        });
        let wb = self.clone();
        self.task(async move {
            let left = left.await;
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            let finished = wb.is_peaks()
                && left
                    .as_ref()
                    .is_ok_and(|state| state.stage == sandhill_proto::PipelineStage::Done);
            wb.pipeline_update(|g| {
                g.sending = false;
                match left {
                    Ok(state) => {
                        g.state = Some(state);
                        if finished {
                            g.handed_over = false;
                        }
                    }
                    Err(err) => g.action_error = Some(format!("{err:#}")),
                }
            });
            if finished {
                wb.pipeline_counts_ready();
            }
        });
    }

    /// Change… where the work folder goes: the server's own chooser, then
    /// the review again; remembered for that server.
    pub fn pipeline_work_folder(&self) {
        let wb = self.clone();
        let chosen = move |path: String| {
            let Some(daemon) = wb.daemon() else {
                return;
            };
            let set = daemon
                .call::<PipelineWorkFolders>(Call::SetPipelineWorkFolder { folder: Some(path) });
            let again = wb.clone();
            wb.task(async move {
                match set.await {
                    Ok(folders) => {
                        again.pipeline_update(|g| g.work_folders = Some(folders));
                        again.pipeline_plan();
                    }
                    Err(err) => {
                        again.pipeline_update(|g| g.action_error = Some(format!("{err:#}")))
                    }
                }
            });
        };
        self.pick_device_folder("Put the Work Folder Here", "Put the Work Folder", chosen);
    }

    /// Check and Repair: sandhill-nextflow's row in R and Python, on this
    /// server.
    pub fn pipeline_repair(&self) {
        crate::welcome::show_page_on(crate::welcome::Page::Ready, &self.host);
    }

    /// Change the Organism…: Your reads, where the organism is picked.
    pub fn pipeline_change_organism(&self) {
        self.guided_open(sandhill_proto::GuidedStepId::Reads);
    }

    /// Open Table: the count table in the data explorer once it is read,
    /// else the file.
    pub fn pipeline_open_table(&self) {
        if self.is_peaks() {
            self.open_file(sandhill_proto::ATAC_COUNTS.into());
            return;
        }
        if let Some(table) = self.guided_counts() {
            return self.guided_view_table(table.name);
        }
        self.open_file(PIPELINE_COUNTS.into());
    }
}

/// The work folder's delete job is under way.
pub fn deleting(state: &PipelineRunState) -> bool {
    state.work_folder.as_ref().is_some_and(|w| w.deleting)
}

/// Keep checking after the last stage until the worker actually exits.
pub(super) fn needs_follow(state: &PipelineRunState) -> bool {
    words::running(state.stage) || state.terminal_running || deleting(state)
}
