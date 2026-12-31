//! The immunofluorescence Guide's workbench side: the record read again
//! after each job and save, sandhill-imaging's review and making, the
//! reader and quality jobs (`docs/protocol.md`, Immunofluorescence images),
//! and every save with the latest revision.

use std::collections::BTreeMap;

use nsh_core::prelude::*;
use sandhill_proto::{
    Call, GuidedAnalysis, GuidedImaging, GuidedInputRole, GuidedStatus, GuidedStepId,
    ImageAssignment, ImageChannelUse, ImageMarker, ImageSample, ImageSamples, ImageSettings,
    ImagingReview, QuickInstalling, SystemStats, TerminalInfo,
};

use super::{
    ChannelRow, ImagesDraft, ImagesGuide, Running, SampleRow, SamplesDraft, Work, sample_groups,
    words,
};
use crate::welcome::install_job::{self, Job};
use crate::workbench::{Workbench, now_ms};

/// The first usable original sample field: the channels' template, as the
/// daemon's.
pub fn template(imaging: &GuidedImaging) -> Option<&sandhill_proto::ImageField> {
    sandhill_proto::channel_template(&imaging.fields)
}

impl Workbench {
    pub(super) fn images_update(&self, f: impl FnOnce(&mut ImagesGuide)) {
        self.guide.images.update(f);
    }

    /// The record was read: the drafts, the review, the device's facts,
    /// any job still running, and the first read once the tools are there.
    pub fn images_open(&self, analysis: &GuidedAnalysis) {
        let Some(project) = self.project_path() else {
            return;
        };
        let fresh = self
            .guide
            .images
            .with_untracked(|g| g.project.as_deref() != Some(project.as_str()));
        if fresh {
            self.guide.images.set(ImagesGuide {
                project: Some(project.clone()),
                ..ImagesGuide::default()
            });
        }
        self.images_take(analysis, false);
        if self.with_quick_untracked(|q| q.step_open.is_none()) == Some(true) {
            self.update_quick(|q| q.step_open = super::super::open_step(analysis, None));
        }
        if fresh {
            self.images_plan(true);
            self.images_stats();
            self.images_find_jobs();
            self.images_storage();
            // A find that ended while the window was away: its rows and
            // failure.
            self.images_cell_progress();
        }
    }

    /// Takes a record read now: its imaging part and fresh drafts.
    /// `landed`: read by `images_reload`, counted down in the same change
    /// that takes its revision.
    fn images_take(&self, analysis: &GuidedAnalysis, landed: bool) {
        let Some(imaging) = analysis.imaging.as_deref().cloned() else {
            if landed {
                self.images_update(ImagesGuide::read_landed);
            }
            return;
        };
        let samples_saved = super::super::step(analysis, GuidedStepId::Samples)
            .is_some_and(|s| super::super::finished(s.status));
        let sheet = analysis
            .inputs
            .iter()
            .find(|i| i.role == GuidedInputRole::SampleSheet)
            .map(|i| i.file.clone());
        let (draft, channels, samples) = self.in_window(|| {
            (
                images_draft(&imaging),
                channels_draft(&imaging),
                samples_draft(&imaging),
            )
        });
        let changed = self
            .guide
            .images
            .with_untracked(|g| g.imaging.as_ref().map(|i| i.revision) != Some(imaging.revision));
        self.images_update(|g| {
            if changed || g.draft.is_none() {
                g.draft = Some(draft);
                g.channels = channels;
                g.samples = samples;
                g.settings_confirmed = None;
                g.exclude_autofluorescence = None;
            }
            if let Some(before) = g.imaging.as_ref().filter(|_| changed) {
                let then = before.bench_samples();
                g.cells.follow_groups(&then, &imaging);
            }
            g.imaging = Some(imaging);
            if landed {
                g.read_landed();
            }
        });
        // Phase 3 reads Measure's pending flag before phase 2 clears it.
        self.images_areas_take(analysis, changed);
        self.images_cells_take(analysis, changed);
        // A sample sheet chosen in Start an Analysis fills Your samples'
        // factors the first time, read where it is.
        if let Some(sheet) = sheet
            && !samples_saved
            && changed
        {
            self.images_read_sheet(sheet, true);
        }
    }

    /// Reads the record again (after a job or a save). It counts as
    /// `reading` until it lands, so call it before ending `sending` or
    /// `running`: nothing is sent with the replaced revision meanwhile.
    pub fn images_reload(&self) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        self.images_update(|g| g.reading += 1);
        let read = daemon.call::<GuidedAnalysis>(Call::GuidedRead {
            project: project.clone(),
        });
        let wb = self.clone();
        self.task(async move {
            let read = read.await;
            if wb.project_path().as_deref() != Some(&project) {
                // Counted down only while these are still this analysis's
                // (another one's start from nothing).
                wb.images_update(|g| {
                    if g.project.as_deref() == Some(project.as_str()) {
                        g.read_landed();
                    }
                });
                return;
            }
            match read {
                Ok(mut analysis) => {
                    analysis.add_missing_steps();
                    wb.update_quick(|q| q.analysis = Some(analysis.clone()));
                    wb.images_take(&analysis, true);
                    // An open image tab of this analysis reads its field again.
                    crate::images::analysis_changed(&wb, &project);
                }
                Err(err) => wb.images_update(|g| {
                    g.read_landed();
                    g.error = Some(format!("{err:#}"));
                }),
            }
            wb.images_settled();
        });
    }

    /// The record as a step's job left it is here, and nothing is on its
    /// way: the agent that asked for the step has its answer, and a step
    /// its card listed after it can start.
    fn images_settled(&self) {
        let mut ended = None;
        self.images_update(|g| {
            if g.running.is_none() && !g.waiting() {
                ended = g.ended.take();
            }
        });
        let Some((id, problem)) = ended else {
            return;
        };
        let done = self
            .guided_analysis()
            .and_then(|a| super::super::step(&a, id).map(|s| super::super::finished(s.status)));
        match problem {
            None if done == Some(true) => super::super::ai_work::finished(self, id),
            None => super::super::ai_work::failed(self, id, "The step did not finish."),
            Some(problem) => super::super::ai_work::failed(self, id, &problem),
        }
    }

    /// sandhill-imaging's review on the analysis's device. `first`: the
    /// first look, which reads the images once the tools are there.
    pub fn images_plan(&self, first: bool) {
        let Some(daemon) = self.daemon() else {
            return;
        };
        let plan = daemon.call::<ImagingReview>(Call::PlanImagingTools);
        let wb = self.clone();
        self.task(async move {
            let plan = plan.await.map_err(|err| format!("{err:#}"));
            let ready = matches!(&plan, Ok(r) if r.tools.plan.state == sandhill_proto::ReadsToolsState::Ready);
            wb.images_update(|g| g.review = Some(plan));
            if first && ready {
                wb.images_maybe_read();
            }
            // The device keeps one review: the cell finders' is read only
            // once the readers need none.
            if ready {
                wb.images_cells_open();
            }
        });
    }

    /// The device's processor and graphics chip, and free space.
    fn images_stats(&self) {
        let Some(daemon) = self.daemon() else {
            return;
        };
        let stats = daemon.call::<SystemStats>(Call::SystemStats {
            path: self.project_path(),
        });
        let wb = self.clone();
        self.task(async move {
            if let Ok(stats) = stats.await {
                wb.images_update(|g| g.stats = Some(stats));
            }
        });
    }

    /// How big the display copies are.
    pub fn images_storage(&self) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let read = daemon.call::<serde_json::Value>(Call::ImageDisplayStorage { project });
        let wb = self.clone();
        self.task(async move {
            if let Ok(value) = read.await {
                let bytes = value["bytes"].as_u64();
                wb.images_update(|g| g.display_bytes = bytes);
            }
        });
    }

    /// A job for this analysis (or the tools') still running when the
    /// window opens: followed as if started here.
    fn images_find_jobs(&self) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let listed = daemon.call::<Vec<TerminalInfo>>(Call::ListTerminals);
        let wb = self.clone();
        self.task(async move {
            let Ok(list) = listed.await else {
                return;
            };
            let found = list.into_iter().find(|t| {
                t.running
                    && match Work::from_title(&t.title) {
                        Some(Work::Tools) => true,
                        Some(_) => t.project.as_deref() == Some(project.as_str()),
                        None => false,
                    }
            });
            if let Some(info) = found {
                let work = Work::from_title(&info.title).expect("an image job");
                let started = info.started_ms.max(info.created_ms);
                wb.images_follow(work, info, None, started);
            }
        });
    }

    /// The first read, when the tools are there and nothing was read yet.
    fn images_maybe_read(&self) {
        let go = self.guide.images.with_untracked(|g| {
            g.running.is_none()
                && g.failed.is_none()
                && g.imaging
                    .as_ref()
                    .is_some_and(|i| i.fields.is_empty() && i.aside.is_empty())
        });
        if go {
            self.images_read();
        }
    }

    /// The review's Make sandhill-imaging (or Repair).
    pub fn images_make(&self) {
        let Some(daemon) = self.daemon() else {
            return;
        };
        let Some(token) = self.guide.images.with_untracked(|g| match &g.review {
            Some(Ok(r)) => r.tools.review.clone(),
            _ => None,
        }) else {
            return;
        };
        self.images_update(|g| {
            g.sending = true;
            g.error = None;
            g.failed = None;
        });
        let started = daemon.call::<QuickInstalling>(Call::RunImagingTools { review: token });
        let wb = self.clone();
        self.task(async move {
            let mut started = started.await;
            // Another window asked for a newer review (each device keeps
            // one): read it again and make once more with its approval.
            if let Err(err) = &started
                && format!("{err:#}").contains("Review sandhill-imaging")
            {
                match daemon.call::<ImagingReview>(Call::PlanImagingTools).await {
                    Ok(review) => {
                        let token = review.tools.review.clone();
                        wb.images_update(|g| g.review = Some(Ok(review)));
                        if let Some(token) = token {
                            started = daemon
                                .call::<QuickInstalling>(Call::RunImagingTools { review: token })
                                .await;
                        }
                    }
                    Err(err) => started = Err(err),
                }
            }
            match started {
                Ok(job) => {
                    wb.images_update(|g| g.sending = false);
                    wb.images_follow(Work::Tools, job.job, Some(job.log), now_ms());
                }
                Err(err) => wb.images_update(|g| {
                    g.sending = false;
                    g.error = Some(format!("sandhill-imaging couldn’t be made: {err:#}"));
                }),
            }
        });
    }

    /// Reads the files (Your images), as a job.
    pub fn images_read(&self) {
        self.images_work(Work::Read, None);
    }

    /// Change the Endings…' Read Again with These Endings: the person's
    /// endings saved, then the files read with them (`[]` goes back to the
    /// usual endings).
    pub fn images_read_with_endings(&self, endings: Vec<String>) {
        self.images_update(|g| g.endings = None);
        self.images_work(Work::Read, Some(endings));
    }

    /// Checks every field (Image quality), as a job.
    pub fn images_check(&self) {
        self.images_work(Work::Quality, None);
    }

    fn images_work(&self, work: Work, endings: Option<Vec<String>>) {
        let Some(project) = self.project_path() else {
            return;
        };
        let allow = self.guide.images.with_untracked(|g| g.allow_node);
        let call = match work {
            Work::Read => Call::ReadImages {
                project,
                allow_scheduler_node: allow,
                channel_endings: endings,
            },
            Work::Quality => Call::CheckImages {
                project,
                allow_scheduler_node: allow,
                author: super::super::ai_work::attribution(self, GuidedStepId::ImageQuality).0,
            },
            _ => return,
        };
        self.images_start(work, call);
    }

    /// Starts a job and follows it.
    pub(super) fn images_start(&self, work: Work, call: Call) {
        let Some(daemon) = self.daemon() else {
            return;
        };
        if work.asked_step().is_some() {
            crate::step_news::ask_once();
        }
        self.images_update(|g| {
            g.sending = true;
            g.error = None;
            g.failed = None;
        });
        let started = daemon.call::<QuickInstalling>(call);
        let wb = self.clone();
        self.task(async move {
            // `running` (or the read) is set before `sending` ends, so the
            // pages never see a moment with neither.
            match started.await {
                Ok(job) => {
                    wb.images_follow(work, job.job, Some(job.log), now_ms());
                    wb.images_update(|g| g.sending = false);
                }
                Err(err) => {
                    // Read again: a refused revision gets the latest.
                    wb.images_reload();
                    wb.images_update(|g| {
                        g.sending = false;
                        let error = format!("{err:#}");
                        g.ended = work.asked_step().map(|id| (id, Some(error.clone())));
                        g.error = Some(error);
                    });
                }
            }
        });
    }

    /// Follows a job to its end, then reads what it made.
    pub(super) fn images_follow(
        &self,
        work: Work,
        info: TerminalInfo,
        log: Option<String>,
        started_ms: i64,
    ) {
        let Some(daemon) = self.daemon() else {
            return;
        };
        let job = Job::new(info, log, work.title().to_string());
        if work == Work::Compare {
            // The comparison before went out of date as this one started
            // (Juanjose, 2026-12-23): however it ends, the page never has it
            // again.
            self.update_quick(|q| {
                let steps = q.analysis.iter_mut().flat_map(|a| a.steps.iter_mut());
                let after = [GuidedStepId::CompareGroups, GuidedStepId::Report];
                for step in steps.filter(|step| after.contains(&step.id)) {
                    if step.status != GuidedStatus::NotRun {
                        step.status = GuidedStatus::OutOfDate;
                    }
                }
            });
        }
        self.images_update(|g| {
            g.running = Some(Running {
                work,
                job: job.clone(),
                started_ms,
                stop_asked: false,
                stopped: false,
            });
        });
        let wb = self.clone();
        let id = job.id.clone();
        self.task(async move {
            let follow = wb.clone();
            install_job::watch(daemon, &job, move |status| {
                let mut ended = None;
                follow.images_update(|g| {
                    if let Some(r) = g.running.as_mut().filter(|r| r.job.id == id) {
                        r.job.update(status);
                        ended = r.job.finished.map(|ok| (ok, r.job.output.clone()));
                    }
                });
                // The find's rows and the add-on's state, read with each
                // look at the job.
                match work {
                    Work::Trial | Work::Find => follow.images_cell_progress(),
                    Work::Tools => follow.images_tools_progress(),
                    Work::Areas => follow.images_area_progress(),
                    _ => {}
                }
                if let Some((ok, output)) = ended {
                    follow.images_ended(work, ok, &output);
                }
                true
            })
            .await;
        });
    }

    fn images_ended(&self, work: Work, ok: bool, output: &str) {
        // Every job but the add-ons' changes the record: it is read again
        // before `running` ends, so nothing is sent with the revision the
        // job replaced (Positive areas right after Find the cells).
        if work != Work::Tools {
            self.images_reload();
        }
        self.images_update(|g| {
            let stopped = g.running.take().is_some_and(|r| r.stopped);
            if !ok {
                g.failed = Some((work, last_lines(output, 6)));
            }
            g.ended = work.asked_step().map(|id| {
                let problem = (!ok).then(|| {
                    if stopped {
                        sandhill_daemon::quick::approved::STOPPED.into()
                    } else {
                        last_lines(output, 6)
                    }
                });
                (id, problem)
            });
        });
        match work {
            Work::Tools => {
                // Made: the review read again, then the images read in an
                // imaging analysis, or a microscope file opened again in
                // its tab.
                self.images_plan(false);
                // A cell finder's add-on goes on to the find or the trial
                // asked for; the readers to the first read.
                let add_on = self
                    .guide
                    .images
                    .with_untracked(|g| g.cells.after_tools.is_some());
                let analysis = self.guided_analysis().is_some_and(|a| super::is_images(&a));
                if self.images_after_addon(ok) {
                    // The NVIDIA card: nothing to read again.
                } else if add_on {
                    self.images_cells_after_tools(ok);
                } else if ok && analysis {
                    self.images_read();
                }
                if ok && let Some(made) = MADE.with(|m| m.borrow_mut().take()) {
                    made();
                }
            }
            // Even a failed read leaves its reasons in the record.
            Work::Read => self.images_storage(),
            Work::Quality
            | Work::Compare
            | Work::Report
            | Work::Calibrate
            | Work::Areas
            | Work::Tissue => {}
            Work::Trial | Work::Find => self.images_cell_progress(),
        }
    }

    /// Stop, asked in the footer's row.
    pub fn images_stop(&self) {
        let Some(daemon) = self.daemon() else {
            return;
        };
        let Some(id) = self
            .guide
            .images
            .with_untracked(|g| g.running.as_ref().map(|r| r.job.id.clone()))
        else {
            return;
        };
        daemon.fire(Call::StopTerminal { terminal: id });
        self.images_update(|g| {
            if let Some(r) = g.running.as_mut() {
                r.stop_asked = false;
                r.stopped = true;
            }
        });
    }

    /// Show Log: the job in Jobs.
    pub fn images_show_log(&self) {
        let Some(daemon) = self.daemon() else {
            return;
        };
        // The running job, or (after a failure) the last job of that kind
        // for this analysis.
        let (running, failed) = self.guide.images.with_untracked(|g| {
            (
                g.running.as_ref().map(|r| r.job.id.clone()),
                g.failed.as_ref().map(|(w, _)| *w),
            )
        });
        if running.is_none() && failed.is_none() {
            return;
        }
        let project = self.project_path();
        let listed = daemon.call::<Vec<TerminalInfo>>(Call::ListTerminals);
        let wb = self.clone();
        self.task(async move {
            let Ok(list) = listed.await else {
                return;
            };
            let found = match (&running, failed) {
                (Some(id), _) => list.into_iter().find(|t| &t.id == id),
                (None, Some(work)) => list
                    .into_iter()
                    .filter(|t| Work::from_title(&t.title) == Some(work))
                    .filter(|t| work == Work::Tools || t.project == project)
                    .max_by_key(|t| t.created_ms),
                (None, None) => None,
            };
            if let Some(info) = found {
                wb.bottom.jobs.show_started(&wb, info);
            }
        });
    }

    // ---- Saves ----------------------------------------------------------------

    pub(super) fn images_revision(&self) -> Option<u64> {
        self.guide
            .images
            .with_untracked(|g| g.imaging.as_ref().map(|i| i.revision))
    }

    /// The revision for a save or a run: none while one is on its way or
    /// the record is still being read again after one
    /// (`ImagesGuide::waiting`), so a run asked right after a save waits
    /// for the save's revision instead of being refused.
    pub(super) fn images_send_revision(&self) -> Option<u64> {
        self.guide.images.with_untracked(ImagesGuide::send_revision)
    }

    /// Sends a save, then reads the record again for the steps' states.
    pub(super) fn images_save(
        &self,
        call: impl FnOnce(String, u64) -> Call,
        then: Option<GuidedStepId>,
    ) {
        let (Some(daemon), Some(project), Some(revision)) = (
            self.daemon(),
            self.project_path(),
            self.images_send_revision(),
        ) else {
            return;
        };
        self.images_update(|g| {
            g.sending = true;
            g.error = None;
        });
        // Saves answer the imaging part or the whole record; either way the
        // record is read again below.
        let saved = daemon.call::<serde_json::Value>(call(project.clone(), revision));
        let wb = self.clone();
        self.task(async move {
            let saved = saved.await;
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            // Read again either way (a stale revision gets the latest),
            // counted before `sending` ends.
            wb.images_reload();
            wb.images_update(|g| g.sending = false);
            match saved {
                Ok(_) => {
                    if let Some(next) = then {
                        wb.update_quick(|q| q.step_open = Some(next));
                    }
                }
                Err(err) => wb.images_update(|g| g.error = Some(format!("{err:#}"))),
            }
        });
    }

    /// Your images' Confirm the Samples, and its choices saved again.
    pub fn images_confirm(&self, then: Option<GuidedStepId>) {
        self.images_confirm_with(then, None);
    }

    /// Go On Without Brightness (question 481): only pictures saved for
    /// display, so the samples are confirmed for counts and areas alone.
    pub fn images_without_brightness(&self) {
        self.images_confirm_with(None, Some(true));
    }

    fn images_confirm_with(&self, then: Option<GuidedStepId>, without_brightness: Option<bool>) {
        let Some((assignments, projection, field_choice, typed, for_all)) =
            self.guide.images.with_untracked(|g| {
                let draft = g.draft.as_ref()?;
                Some((
                    assignments(draft),
                    draft.projection,
                    draft.field_choice,
                    draft.pixel.get_untracked(),
                    draft.pixel_for_all.get_untracked(),
                ))
            })
        else {
            return;
        };
        let needs = self
            .guide
            .images
            .with_untracked(|g| g.imaging.as_ref().is_some_and(words::needs_pixel));
        let pixel = parse_pixel(&typed);
        if pixel.is_none() && for_all && !typed.trim().is_empty() {
            self.images_update(|g| {
                g.error = Some("Type the pixel size as a number of µm, such as 0.65.".into())
            });
            return;
        }
        if needs && pixel.is_none() {
            self.images_update(|g| {
                g.error = Some("Type the pixel size in µm: the files don’t carry it.".into())
            });
            return;
        }
        self.images_save(
            move |project, revision| Call::SaveImages {
                project,
                revision,
                assignments,
                projection,
                field_choice,
                manual_pixel_um: pixel.map(|p| [p, p]),
                pixel_for_all: for_all,
                without_brightness,
            },
            then,
        );
    }

    /// Choose the Microscope Files… and Choose Another Folder…: another
    /// folder on the analysis's device (the Mac's own window on this Mac,
    /// Sandhill's chooser on a server), its images read in place of these.
    pub fn images_change_folder(&self) {
        let Some(daemon) = self.daemon() else {
            return;
        };
        let wb = self.clone();
        if self.host == sandhill_link::LOCAL {
            let picked = crate::checks::pick_paths(
                crate::checks::OpenDialog::folders().button_label("Choose"),
            );
            self.task(async move {
                if let Ok(Some(paths)) = picked.await
                    && let Some(path) = paths.into_iter().next()
                {
                    wb.images_take_folder(path.to_string_lossy().into_owned());
                }
            });
            return;
        }
        let dialog = crate::welcome::folder_dialog::FolderDialog::new(
            daemon,
            format!(
                "Choose the Images Folder on {}",
                crate::welcome::host_label(&self.host)
            ),
            "Choose".into(),
            None,
            Vec::new(),
            std::rc::Rc::new(move |picked: Option<String>| {
                wb.guide.chooser.set(None);
                if let Some(path) = picked {
                    wb.images_take_folder(path);
                }
            }),
        );
        self.guide.chooser.set(Some(dialog));
    }

    /// The folder chosen: the analysis's images replaced, then read.
    fn images_take_folder(&self, folder: String) {
        let (Some(daemon), Some(project), Some(revision)) = (
            self.daemon(),
            self.project_path(),
            self.images_send_revision(),
        ) else {
            return;
        };
        self.images_update(|g| {
            g.sending = true;
            g.error = None;
            g.failed = None;
            g.endings = None;
        });
        let changed = daemon.call::<GuidedImaging>(Call::ChangeImagesFolder {
            project: project.clone(),
            revision,
            folder,
        });
        let wb = self.clone();
        self.task(async move {
            let changed = changed.await;
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            wb.images_reload();
            wb.images_update(|g| g.sending = false);
            match changed {
                Ok(_) => {
                    wb.update_quick(|q| q.step_open = Some(GuidedStepId::Images));
                    // The read sends no revision.
                    wb.images_read();
                }
                Err(err) => wb.images_update(|g| g.error = Some(format!("{err:#}"))),
            }
        });
    }

    /// A draft change of Your images: saved at once once confirmed.
    pub fn images_edit(&self, edit: impl FnOnce(&mut ImagesDraft)) {
        self.images_update(|g| {
            if let Some(d) = g.draft.as_mut() {
                edit(d);
            }
        });
        let confirmed = self
            .guided_analysis()
            .and_then(|a| a.steps.first().map(|s| s.status == GuidedStatus::Done))
            .unwrap_or(false);
        if confirmed {
            self.images_confirm(None);
        }
    }

    /// Channels' Continue.
    pub fn images_save_channels(&self) {
        // Measure is sent once the channel map has its new revision.
        self.guide.images.update(|g| g.cells.measure_pending = true);
        let Some(markers) = self.guide.images.with_untracked(|g| {
            let rows = g.channels.as_ref()?;
            Some(
                rows.iter()
                    .map(|row| ImageMarker {
                        marker: row.marker.get_untracked().trim().to_string(),
                        use_as: row.use_as,
                        colour: row.colour.clone(),
                        source_channels: BTreeMap::new(),
                    })
                    .collect::<Vec<_>>(),
            )
        }) else {
            return;
        };
        self.images_save(
            move |project, revision| Call::SaveImageChannels {
                project,
                revision,
                markers,
            },
            Some(GuidedStepId::Samples),
        );
    }

    pub fn images_edit_channel(&self, ix: usize, edit: impl FnOnce(&mut ChannelRow)) {
        self.images_update(|g| {
            if let Some(row) = g.channels.as_mut().and_then(|rows| rows.get_mut(ix)) {
                edit(row);
            }
        });
    }

    /// Your samples' Continue.
    pub fn images_save_samples(&self) {
        let Some(samples) = self
            .guide
            .images
            .with_untracked(|g| g.samples.as_ref().map(samples_of))
        else {
            return;
        };
        self.images_save(
            move |project, revision| Call::SaveImageSamples {
                project,
                revision,
                samples,
            },
            Some(GuidedStepId::ImageQuality),
        );
    }

    pub fn images_edit_samples(&self, edit: impl FnOnce(&mut SamplesDraft)) {
        self.images_update(|g| {
            if let Some(d) = g.samples.as_mut() {
                edit(d);
            }
        });
    }

    /// A factor cell's value, picked from its dropdown (`""` is Empty).
    pub fn images_factor_value(&self, row: usize, col: usize, value: String) {
        self.guide.images.with_untracked(|g| {
            if let Some(v) = g
                .samples
                .as_ref()
                .and_then(|d| d.rows.get(row))
                .and_then(|r| r.2.get(col))
            {
                v.set(value);
            }
        });
        self.images_edit_samples(|d| d.typing = None);
    }

    /// New Value… in a factor cell's dropdown: the cell becomes a field
    /// (`None` when the typing ends).
    pub fn images_factor_typing(&self, cell: Option<(usize, usize)>) {
        self.images_edit_samples(|d| d.typing = cell);
    }

    /// A new factor column, every sample's value empty.
    pub fn images_add_factor(&self) {
        let (name, values) = self.in_window(|| {
            let rows = self
                .guide
                .images
                .with_untracked(|g| g.samples.as_ref().map_or(0, |s| s.rows.len()));
            (
                signal(String::new()),
                (0..rows).map(|_| signal(String::new())).collect::<Vec<_>>(),
            )
        });
        self.images_edit_samples(|d| {
            d.factors.push(name);
            for (row, value) in d.rows.iter_mut().zip(values) {
                row.2.push(value);
            }
            if d.group.is_none() {
                d.group = Some(d.factors.len() - 1);
            }
        });
    }

    /// A sample sheet on the analysis's device fills the factors.
    pub fn images_read_sheet(&self, file: String, first: bool) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let path = if file.starts_with('/') {
            file.clone()
        } else {
            format!("{}/{file}", project.trim_end_matches('/'))
        };
        let read = daemon.call::<Vec<ImageSample>>(Call::ReadImageSampleSheet {
            path,
            worksheet: None,
        });
        let wb = self.clone();
        self.task(async move {
            match read.await {
                Ok(rows) => wb.images_take_sheet(&rows, words::file_name(&file)),
                Err(err) if !first => wb.images_update(|g| g.error = Some(format!("{err:#}"))),
                Err(_) => {}
            }
        });
    }

    fn images_take_sheet(&self, sheet: &[ImageSample], name: &str) {
        let Some(current) = self.guide.images.with_untracked(|g| g.samples.clone()) else {
            return;
        };
        let mut names: Vec<String> = Vec::new();
        for row in sheet {
            for key in row.factors.keys() {
                if !names.contains(key) {
                    names.push(key.clone());
                }
            }
        }
        if names.is_empty() {
            return;
        }
        let made = self.in_window(|| {
            let factors: Vec<Signal<String>> = names.iter().map(|n| signal(n.clone())).collect();
            let rows: Vec<(String, bool, Vec<Signal<String>>)> = current
                .rows
                .iter()
                .map(|(sample, keep, _)| {
                    let found = sheet.iter().find(|r| r.sample == *sample);
                    (
                        sample.clone(),
                        found.map_or(*keep, |r| r.keep),
                        names
                            .iter()
                            .map(|n| {
                                signal(
                                    found
                                        .and_then(|r| r.factors.get(n))
                                        .cloned()
                                        .unwrap_or_default(),
                                )
                            })
                            .collect(),
                    )
                })
                .collect();
            (factors, rows)
        });
        let name = name.to_string();
        self.images_edit_samples(move |d| {
            d.factors = made.0;
            d.rows = made.1;
            d.group = Some(0);
            d.pairs = None;
            d.from_sheet = Some(name);
        });
    }

    /// Image quality's switches, saved at once.
    pub fn images_save_quality(&self, settings_confirmed: bool, exclude_autofluorescence: bool) {
        self.images_update(|g| {
            g.settings_confirmed = Some(settings_confirmed);
            g.exclude_autofluorescence = Some(exclude_autofluorescence);
        });
        self.images_save(
            move |project, revision| Call::SaveImageQuality {
                project,
                revision,
                settings_confirmed,
                exclude_autofluorescence,
            },
            None,
        );
    }

    /// Leave Out a Field… with its reason, or a field used again.
    pub fn images_exclusion(&self, field: String, reason: Option<String>) {
        self.images_update(|g| g.leave_out = None);
        self.images_save(
            move |project, revision| Call::SetImageExclusion {
                project,
                revision,
                field,
                reason,
            },
            None,
        );
    }

    /// Leave Out a Field…: its row asks, with a reason.
    pub fn images_ask_leave_out(&self, field: String) {
        let reason = self.in_window(|| signal(String::new()));
        self.images_update(|g| g.leave_out = Some((field, reason)));
    }

    /// The display copies' Delete, after its card asked.
    pub fn images_delete_displays(&self) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        self.images_update(|g| g.delete_asked = false);
        let deleted = daemon.call::<serde_json::Value>(Call::DeleteImageDisplays { project });
        let wb = self.clone();
        self.task(async move {
            if let Err(err) = deleted.await {
                wb.images_update(|g| g.error = Some(format!("{err:#}")));
            }
            wb.images_storage();
            if let Some(project) = wb.project_path() {
                crate::images::analysis_changed(&wb, &project);
            }
        });
    }
}

/// The last `n` lines of a log.
pub fn last_lines(output: &str, n: usize) -> String {
    let lines: Vec<&str> = output.lines().filter(|l| !l.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

/// The job's latest progress line ("File 3 of 79 · reading …").
pub fn progress_line(output: &str) -> Option<String> {
    output
        .lines()
        .rev()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map(str::to_string)
}

fn parse_pixel(text: &str) -> Option<f64> {
    text.trim()
        .replace(',', ".")
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && *v > 0.0)
}

/// The pixel size typed, or whom it is for, isn't what the record has.
pub fn pixel_changed(settings: &ImageSettings, typed: &str, for_all: bool) -> bool {
    let was = settings.manual_pixel_um.map(|um| words::number(um[0], 4));
    let was = was.as_deref().and_then(parse_pixel);
    let now = parse_pixel(typed);
    was != now || (now.is_some() && for_all != settings.pixel_for_all)
}

/// Your images' rows as the record has them.
fn images_draft(imaging: &GuidedImaging) -> ImagesDraft {
    ImagesDraft {
        rows: sample_groups(imaging)
            .into_iter()
            .map(|(sample, role, fields)| SampleRow {
                name: signal(sample.clone()),
                role_now: signal(role),
                was: sample,
                role,
                fields: fields.iter().map(|f| f.id.clone()).collect(),
            })
            .collect(),
        field_choice: imaging.settings.field_choice,
        projection: imaging.settings.projection,
        pixel: signal(
            imaging
                .settings
                .manual_pixel_um
                .map(|p| words::number(p[0], 4))
                .unwrap_or_default(),
        ),
        pixel_for_all: signal(imaging.settings.pixel_for_all),
        each_field: false,
    }
}

/// The assignments Confirm the Samples sends: every field with its row's
/// name and role.
pub fn assignments(draft: &ImagesDraft) -> Vec<ImageAssignment> {
    draft
        .rows
        .iter()
        .flat_map(|row| {
            let sample = row.name.get_untracked().trim().to_string();
            let role = row.role_now.get_untracked();
            row.fields.iter().map(move |field| ImageAssignment {
                field: field.clone(),
                sample: sample.clone(),
                role,
            })
        })
        .collect()
}

/// Channels' rows: the record's markers, else suggestions from the
/// template field's channels.
fn channels_draft(imaging: &GuidedImaging) -> Option<Vec<ChannelRow>> {
    let template = template(imaging)?;
    if imaging.channel_map.len() == template.channels.len() {
        return Some(
            imaging
                .channel_map
                .iter()
                .map(|m| ChannelRow {
                    marker: signal(m.marker.clone()),
                    use_as: m.use_as,
                    colour: m.colour.clone(),
                })
                .collect(),
        );
    }
    if template.dab() {
        return Some(
            template
                .channels
                .iter()
                .enumerate()
                .map(|(i, c)| ChannelRow {
                    marker: signal(c.name.clone().unwrap_or_default()),
                    use_as: match i {
                        0 => ImageChannelUse::Nuclei,
                        1 => ImageChannelUse::Marker,
                        _ => ImageChannelUse::NotUsed,
                    },
                    colour: c.colour.clone(),
                })
                .collect(),
        );
    }
    let uses = words::suggested_uses(&template.channels);
    Some(
        template
            .channels
            .iter()
            .enumerate()
            .map(|(i, c)| ChannelRow {
                marker: signal(if uses[i] == ImageChannelUse::NotUsed {
                    String::new()
                } else {
                    words::suggested_marker(c, i)
                }),
                use_as: uses[i],
                colour: None,
            })
            .collect(),
    )
}

/// Your samples' rows and factor columns from the record.
fn samples_draft(imaging: &GuidedImaging) -> Option<SamplesDraft> {
    let s = &imaging.samples;
    if s.rows.is_empty() {
        return None;
    }
    let mut names: Vec<String> = Vec::new();
    if let Some(g) = &s.group_factor {
        names.push(g.clone());
    }
    for row in &s.rows {
        for key in row.factors.keys() {
            if !names.contains(key) {
                names.push(key.clone());
            }
        }
    }
    let group = s
        .group_factor
        .as_ref()
        .and_then(|g| names.iter().position(|n| n == g))
        .or_else(|| names.iter().position(|n| n == "group"))
        .or((!names.is_empty()).then_some(0));
    let pairs = s
        .batch_factor
        .as_ref()
        .and_then(|b| names.iter().position(|n| n == b));
    Some(SamplesDraft {
        unit: s.unit.or_else(|| {
            template(imaging)
                .filter(|f| f.dab())
                .map(|_| sandhill_proto::ImageSampleUnit::Person)
        }),
        factors: names.iter().map(|n| signal(n.clone())).collect(),
        rows: s
            .rows
            .iter()
            .map(|row| {
                (
                    row.sample.clone(),
                    row.keep,
                    names
                        .iter()
                        .map(|n| signal(row.factors.get(n).cloned().unwrap_or_default()))
                        .collect(),
                )
            })
            .collect(),
        group,
        pairs,
        from_sheet: None,
        typing: None,
    })
}

/// What Your samples' Continue sends.
pub fn samples_of(d: &SamplesDraft) -> ImageSamples {
    let names: Vec<String> = d
        .factors
        .iter()
        .map(|f| f.get_untracked().trim().to_string())
        .collect();
    let named = |ix: Option<usize>| {
        ix.and_then(|i| names.get(i))
            .filter(|n| !n.is_empty())
            .cloned()
    };
    ImageSamples {
        unit: d.unit,
        group_factor: named(d.group),
        batch_factor: named(d.pairs),
        rows: d
            .rows
            .iter()
            .map(|(sample, keep, values)| ImageSample {
                sample: sample.clone(),
                fields: 0,
                usable_fields: 0,
                keep: *keep,
                factors: names
                    .iter()
                    .zip(values)
                    .filter(|(name, _)| !name.is_empty())
                    .map(|(name, value)| (name.clone(), value.get_untracked().trim().to_string()))
                    .collect(),
            })
            .collect(),
        checks: Vec::new(),
        table: None,
    }
}

/// The reason a sample's fields are left out from Your images' Use.
pub const NOT_USED: &str = "Not used, unticked in Your images.";

impl Workbench {
    /// Your images' Use: every field of the row left out, or used again.
    pub fn images_use_sample(&self, ix: usize, on: bool) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let Some((fields, revision)) = self.guide.images.with_untracked(|g| {
            let revision = g.send_revision()?;
            let imaging = g.imaging.as_ref()?;
            let row = g.draft.as_ref()?.rows.get(ix)?;
            let fields: Vec<String> = row
                .fields
                .iter()
                .filter(|id| {
                    imaging
                        .fields
                        .iter()
                        .find(|f| f.id == **id)
                        .is_some_and(|f| f.exclusion.is_some() == on)
                })
                .cloned()
                .collect();
            Some((fields, revision))
        }) else {
            return;
        };
        if fields.is_empty() {
            return;
        }
        self.images_update(|g| {
            g.sending = true;
            g.error = None;
        });
        let wb = self.clone();
        self.task(async move {
            let mut revision = revision;
            for field in fields {
                let saved = daemon
                    .call::<GuidedImaging>(Call::SetImageExclusion {
                        project: project.clone(),
                        revision,
                        field,
                        reason: (!on).then(|| NOT_USED.to_string()),
                    })
                    .await;
                match saved {
                    Ok(state) => revision = state.revision,
                    Err(err) => {
                        wb.images_update(|g| g.error = Some(format!("{err:#}")));
                        break;
                    }
                }
            }
            wb.images_reload();
            wb.images_update(|g| g.sending = false);
        });
    }

    /// A field in the image view, as a tab after the Guide.
    pub fn images_open_field(&self, field: String) {
        let Some(project) = self.project_path() else {
            return;
        };
        crate::quick::guided::images::view_hook::open_field(self, project, field);
    }

    /// A counting square in the image view: its field, zoomed to it.
    pub fn images_open_square(&self, square: &super::area_facts::SavedSquare) {
        let Some(project) = self.project_path() else {
            return;
        };
        let ask = crate::images::SquareAsk {
            field: square.field.clone(),
            id: square.id.clone(),
            bounds: square.bounds,
        };
        crate::quick::guided::images::view_hook::open_square(self, project, ask);
    }

    /// A small picture of a field (Channels, Image quality).
    pub fn images_picture(&self, field: String, width: f32, crop: Option<[u32; 4]>) -> View {
        let Some(project) = self.project_path() else {
            return super::view::black(width);
        };
        crate::quick::guided::images::view_hook::small_view(self, project, field, width, crop)
    }

    /// Your samples' Choose a Sample Sheet…: a table on the analysis's
    /// device, read where it is.
    pub fn images_choose_sheet(&self) {
        let Some(daemon) = self.daemon() else {
            return;
        };
        let wb = self.clone();
        if self.host == sandhill_link::LOCAL {
            let picked = crate::checks::pick_paths(
                crate::checks::OpenDialog::files().button_label("Choose"),
            );
            self.task(async move {
                if let Ok(Some(paths)) = picked.await
                    && let Some(path) = paths.into_iter().next()
                {
                    wb.images_read_sheet(path.to_string_lossy().into_owned(), false);
                }
            });
            return;
        }
        let start = self.project_path();
        let dialog = crate::welcome::folder_dialog::FolderDialog::new(
            daemon,
            "Choose a Sample Sheet".into(),
            "Choose".into(),
            start,
            Vec::new(),
            std::rc::Rc::new(move |picked: Option<String>| {
                wb.guide.chooser.set(None);
                if let Some(path) = picked {
                    wb.images_read_sheet(path, false);
                }
            }),
        )
        .files(crate::welcome::start_analysis::is_table, false);
        self.guide.chooser.set(Some(dialog));
    }
}

#[cfg(test)]
pub(super) fn tests_draft(imaging: &GuidedImaging) -> ImagesDraft {
    images_draft(imaging)
}

#[cfg(test)]
pub(super) fn tests_channels(imaging: &GuidedImaging) -> Option<Vec<ChannelRow>> {
    channels_draft(imaging)
}

#[cfg(test)]
pub(super) fn tests_samples(imaging: &GuidedImaging) -> Option<SamplesDraft> {
    samples_draft(imaging)
}

thread_local! {
    /// What runs once sandhill-imaging is made from a microscope file's
    /// tab: the file opened again there.
    static MADE: std::cell::RefCell<Option<std::rc::Rc<dyn Fn()>>> = const { std::cell::RefCell::new(None) };
}

impl Workbench {
    /// Make sandhill-imaging from a microscope file's tab (question 491):
    /// the same review and job; `made` runs once it is ready.
    pub fn images_make_then(&self, made: std::rc::Rc<dyn Fn()>) {
        MADE.with(|m| *m.borrow_mut() = Some(made));
        self.images_make();
    }

    /// The review for a microscope file's tab: read once, with the device's
    /// facts.
    pub fn images_review_for_files(&self) {
        let (review, stats) = self
            .guide
            .images
            .with_untracked(|g| (g.review.is_some(), g.stats.is_some()));
        if !review {
            self.images_plan(false);
        }
        if !stats {
            self.images_stats();
        }
    }
}
