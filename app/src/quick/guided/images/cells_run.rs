//! Phase 2's calls from the workbench (`docs/protocol.md`, Cells and
//! markers): Channels' Measure saved after the channel map, the cell
//! finders' add-on review and job, finding cells (a trial or every field)
//! and its rows, the fixes and the confirmation, the lines, Compare groups
//! and the report. Every save carries the latest revision; every job is
//! followed like phase 1's, and the record is read again when it ends.

use nsh_core::prelude::*;
use sandhill_proto::{
    Call, CellCorrection, CellDevice, CellFinder, CellMarkerUse, CellThreshold, DoublePositive,
    GuidedAnalysis, GuidedStepId, HandCount, ImageChannelUse, ImageComparison,
    ImagingCellToolsReview, QuickInstalling,
};

use super::Work;
use super::cells::{AfterTools, CellsGuide, FindDraft, LineDraft, Measure};
use super::facts::{self, CellProgress, ComparisonPlan, MarkerLine, ToolsProgress};
use crate::quick::guided::{ai_plans, ai_work};
use crate::workbench::{Workbench, now_ms};

/// What the found cells depend on: Find's full run and Check's fixes.
fn found_key(analysis: &GuidedAnalysis) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for id in [
        sandhill_proto::GuidedStepId::FindCells,
        sandhill_proto::GuidedStepId::CheckCells,
    ] {
        if let Some(s) = super::super::step(analysis, id) {
            s.facts.to_string().hash(&mut h);
        }
    }
    h.finish()
}

impl Workbench {
    pub(super) fn cells_update(&self, f: impl FnOnce(&mut CellsGuide)) {
        self.guide.images.update(|g| f(&mut g.cells));
    }

    fn cells_with<T>(&self, f: impl FnOnce(&CellsGuide) -> T) -> T {
        self.guide.images.with_untracked(|g| f(&g.cells))
    }

    /// A record read now: Measure's rows, Find's settings, and Measure sent
    /// once Channels' save has given a new revision.
    pub(super) fn images_cells_take(&self, analysis: &GuidedAnalysis, changed: bool) {
        let rows = analysis
            .imaging
            .as_deref()
            .map(|i| i.channel_map.len())
            .unwrap_or(0);
        let positive = facts::positive(analysis);
        let saved = facts::channels(analysis).positive_cells;
        let find = facts::find(analysis);
        let pending = self.cells_with(|c| c.measure_pending);
        self.cells_update(|c| {
            // "Undo…?" names a fix by its place in the list.
            if changed {
                c.undo_asked = None;
            }
            if !pending && (changed || c.measure.is_none()) {
                c.measure = Some(measure_of(saved.as_deref(), rows));
            }
            if analysis.kind == sandhill_proto::GuidedKind::Brightfield {
                c.measure = Some(vec![
                    Measure::Chosen(None),
                    Measure::Chosen(Some(sandhill_proto::CellCompartment::Nucleus)),
                    Measure::Chosen(None),
                    Measure::Chosen(None),
                    Measure::Chosen(None),
                ]);
                c.settings.finder = CellFinder::Classical;
                c.settings.growth_um = 0.;
                c.dab_rule
                    .get_or_insert_with(|| std::array::from_fn(|_| signal(String::new())));
                c.dab_bands
                    .get_or_insert_with(|| [signal("2".into()), signal("3".into())]);
            } else {
                c.dab_rule = None;
                c.dab_bands = None;
            }
            if !c.settings_set
                && let Some(run) = find.full.as_ref().or(find.trial.as_ref())
            {
                c.settings = run.settings.clone();
            }
        });
        if pending && changed {
            self.cells_update(|c| c.measure_pending = false);
            self.images_send_markers(None);
        }
        // Positive cells: the saved lines as drafts the first time, and the
        // lines read once the cells are checked (again after a change).
        self.cells_update(|c| {
            if c.drafts.is_empty() && c.lines.is_none() {
                for line in &positive.thresholds {
                    if line.method == sandhill_proto::CellThresholdMethod::Manual {
                        c.drafts.insert(
                            line.channel,
                            LineDraft {
                                value: line.value,
                                method: line.method,
                            },
                        );
                    }
                }
                if !positive.thresholds.is_empty() {
                    c.groups_hidden = positive.groups_hidden;
                }
                if let Some(d) = &positive.double_positive {
                    c.double = Some(d.clone());
                }
            }
        });
        let checked = super::super::step(analysis, sandhill_proto::GuidedStepId::CheckCells)
            .is_some_and(|s| super::super::finished(s.status));
        let (none, loading) = self.cells_with(|c| (c.lines.is_none(), c.loading_lines));
        if checked && !loading && (none || changed) {
            self.images_lines();
        }
        // Compare groups: its measures, once the lines are saved (or no
        // marker is measured).
        let positive_done =
            super::super::step(analysis, sandhill_proto::GuidedStepId::PositiveCells)
                .is_some_and(|s| super::super::finished(s.status));
        let no_markers = facts::channels(analysis)
            .positive_cells
            .is_some_and(|m| m.is_empty());
        // The found cells' table and nucleus sizes, read again when Find's
        // run or Check's fixes change.
        if find.full.is_some() {
            let key = found_key(analysis);
            if self.cells_with(|c| c.found_for) != Some(key) {
                self.images_found_cells(key);
            }
        }
        // Each sample's shares, read for lines saved before the record kept
        // them.
        let read = self.cells_with(|c| c.shares.is_some());
        if positive_done && positive.sample_shares.is_empty() && (!read || changed) {
            self.images_sample_shares();
        }
        // Positive areas measured: its areas and vessels can be compared
        // without any cell found (vessels only).
        let areas_done = super::super::step(analysis, sandhill_proto::GuidedStepId::PositiveAreas)
            .is_some_and(|s| super::super::finished(s.status));
        let planned = self.cells_with(|c| c.plan.is_some());
        if (positive_done || areas_done || (checked && no_markers)) && (!planned || changed) {
            self.images_compare_plan();
        }
    }

    /// The marker whose line is shown.
    pub fn images_show_line(&self, ix: usize) {
        self.cells_update(|c| c.shown = ix);
    }

    /// The double-positive share's denominator (question 513), saved with
    /// the lines.
    pub fn images_double_denominator(&self, d: sandhill_proto::DoublePositiveDenominator) {
        let lines = self.cells_with(|c| match &c.lines {
            Some(Ok(l)) if l.len() >= 2 => Some([l[0].channel, l[1].channel]),
            _ => None,
        });
        let Some(channels) = lines else {
            return;
        };
        self.cells_update(|c| {
            let channels = c.double.as_ref().map_or(channels, |d| d.channels);
            c.double = Some(DoublePositive {
                channels,
                denominator: d,
            });
        });
        if let Err(e) = self.images_save_lines() {
            self.images_update(|g| g.error = Some(e));
        }
    }

    /// Change… on the saved lines, or back to them.
    pub fn images_edit_lines(&self, on: bool) {
        self.cells_update(|c| c.editing_lines = on);
    }

    /// A Measure menu's choice for Channels row `ix`.
    pub fn images_measure(&self, ix: usize, choice: Option<sandhill_proto::CellCompartment>) {
        self.cells_update(|c| {
            // Before Channels is first saved the record has no channel map,
            // so the rows are still guesses: grow the list to this row.
            let m = c.measure.get_or_insert_with(Vec::new);
            if m.len() <= ix {
                m.resize(ix + 1, Measure::Guess);
            }
            m[ix] = Measure::Chosen(choice);
        });
    }

    /// The markers measured for Positive cells, after the channel map
    /// (questions 501 and 502: a guess counts as chosen once continued).
    /// Phase 3's area ticks follow with the revision this save gives.
    pub fn images_send_markers(&self, then: Option<sandhill_proto::GuidedStepId>) {
        let Some((markers, areas)) = self.guide.images.with_untracked(|g| {
            let rows = g.channels.as_ref()?;
            Some((
                markers_chosen(rows, g.cells.measure.as_ref()?),
                g.areas
                    .picks
                    .as_ref()
                    .map(|p| {
                        super::areas_run::area_markers_chosen(rows, p, g.areas.suggested.as_ref())
                    })
                    .unwrap_or_default(),
            ))
        }) else {
            return;
        };
        self.images_send_measures(markers, areas, then);
    }

    // ---- The finders' add-on ---------------------------------------------------

    /// The add-on's review for a finder: the classical tools (scikit-image
    /// and Shapely), InstanSeg, or Cellpose on request.
    pub fn images_cell_plan(&self, finder: CellFinder) {
        let Some(daemon) = self.daemon() else {
            return;
        };
        self.cells_update(|c| c.reviewing = true);
        let plan = daemon.call::<ImagingCellToolsReview>(Call::PlanImageCellTools { finder });
        let wb = self.clone();
        self.task(async move {
            let plan = plan.await.map_err(|err| format!("{err:#}"));
            wb.cells_update(|c| {
                c.reviewing = false;
                c.review = Some((finder, plan));
            });
        });
    }

    /// Add and Find the Cells, Add and Try, or Cellpose's Add: the reviewed
    /// add-on made as a job, then what comes after it.
    pub fn images_cell_make(&self, finder: CellFinder, after: AfterTools) {
        let Some(daemon) = self.daemon() else {
            return;
        };
        let Some(token) = self.cells_with(|c| match c.review_for(finder) {
            Some(Ok(r)) => r.imaging.tools.review.clone(),
            _ => None,
        }) else {
            return;
        };
        self.images_update(|g| {
            g.sending = true;
            g.error = None;
            g.failed = None;
            g.cells.after_tools = Some(after);
            g.cells.tools = None;
        });
        let started = daemon.call::<QuickInstalling>(Call::RunImagingTools { review: token });
        let wb = self.clone();
        self.task(async move {
            let mut started = started.await;
            // Each device keeps one review: another window's newer one is
            // read again and approved once more.
            if let Err(err) = &started
                && format!("{err:#}").contains("Review sandhill-imaging")
            {
                match daemon
                    .call::<ImagingCellToolsReview>(Call::PlanImageCellTools { finder })
                    .await
                {
                    Ok(review) => {
                        let token = review.imaging.tools.review.clone();
                        wb.cells_update(|c| c.review = Some((finder, Ok(review))));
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
                    g.cells.after_tools = None;
                    g.error = Some(format!("The add-on couldn’t be added: {err:#}"));
                }),
            }
        });
    }

    /// The add-on job's state, read while it runs.
    pub(super) fn images_tools_progress(&self) {
        let Some(daemon) = self.daemon() else {
            return;
        };
        let read = daemon.call::<Option<ToolsProgress>>(Call::ImageToolsProgress);
        let wb = self.clone();
        self.task(async move {
            if let Ok(progress) = read.await {
                wb.cells_update(|c| c.tools = progress);
            }
        });
    }

    /// After the add-on job: its review read again, then the find or the
    /// trial asked for before it.
    pub(super) fn images_cells_after_tools(&self, ok: bool) {
        let (after, finder) = self.cells_with(|c| {
            (
                c.after_tools,
                c.review.as_ref().map(|(f, _)| *f).unwrap_or_default(),
            )
        });
        self.cells_update(|c| c.after_tools = None);
        self.images_tools_progress();
        if after.is_none() {
            return;
        }
        self.images_cell_plan(finder);
        if ok {
            match after {
                Some(AfterTools::Find) => self.images_find(false),
                Some(AfterTools::Trial) => self.images_find(true),
                _ => {}
            }
        }
    }

    // ---- Finding the cells ----------------------------------------------------

    /// Find the Cells (every field) or Try on a Few Fields. Find Again's
    /// question was answered first when there are fixes (question 508).
    pub fn images_find(&self, trial: bool) {
        let (Some(project), Some(revision)) = (self.project_path(), self.images_send_revision())
        else {
            return;
        };
        let (settings, replace_fixes, allow) = self.guide.images.with_untracked(|g| {
            (
                {
                    let mut settings = g.cells.settings.clone();
                    settings.dab_rule = g
                        .cells
                        .dab_rule
                        .map(|rule| rule.map(|item| item.get_untracked().trim().to_owned()));
                    settings
                },
                g.cells.find_again && !trial,
                g.allow_node,
            )
        });
        self.cells_update(|c| {
            c.find_again = false;
            c.progress = None;
            c.show_classical = false;
        });
        let author = (!trial).then(|| ai_work::attribution(self, GuidedStepId::FindCells).0);
        let author = author.flatten();
        debug_assert!(
            author.is_none()
                || ai_work::as_planned(self, |plans| ai_plans::cells_as_planned(plans, &settings)),
            "an approved step asks for something else than its plan: {settings:?}"
        );
        let work = if trial { Work::Trial } else { Work::Find };
        self.images_start(
            work,
            Call::FindImageCells {
                project,
                revision,
                settings,
                trial,
                replace_fixes,
                allow_scheduler_node: allow,
                author,
            },
        );
    }

    /// Try Other Fields: the trial again on fields it didn't use, with its
    /// settings (followed like the trial; its job has the same title).
    pub fn images_try_other_fields(&self) {
        let (Some(project), Some(revision)) = (self.project_path(), self.images_send_revision())
        else {
            return;
        };
        let allow = self.guide.images.with_untracked(|g| g.allow_node);
        self.cells_update(|c| {
            c.progress = None;
            c.show_classical = false;
        });
        self.images_start(
            Work::Trial,
            Call::TryOtherImageFields {
                project,
                revision,
                allow_scheduler_node: allow,
            },
        );
    }

    /// Undo: the last cell fix reversed (regions and fields left out stay).
    pub fn images_undo_fix(&self) {
        self.images_save(
            |project, revision| Call::UndoImageCellFix { project, revision },
            None,
        );
    }

    /// Undo… in the list: one fix taken back, with the later fixes in its
    /// field that use its cells (`undo_listed_image_cell_fix`).
    pub fn images_undo_listed_fix(&self, field: String, index: usize) {
        self.cells_update(|c| c.undo_asked = None);
        self.images_save(
            move |project, revision| Call::UndoListedImageCellFix {
                project,
                revision,
                field: field.clone(),
                index,
            },
            None,
        );
    }

    /// New Patches: the check sheet's patches chosen again (the hand
    /// counts stay).
    pub fn images_new_patches(&self) {
        self.images_save(
            |project, revision| Call::RefreshImageCheckPatches { project, revision },
            None,
        );
    }

    /// The graphics chip failed (question 506): every field again on the
    /// processor, or on the chip once more.
    pub fn images_find_on(&self, device: CellDevice) {
        self.cells_update(|c| {
            c.settings.device = device;
            c.settings_set = true;
        });
        self.images_find(false);
    }

    /// The window opened on this analysis: the add-on's review for the
    /// finder in use.
    pub(super) fn images_cells_open(&self) {
        let finder = self.cells_with(|c| c.settings.finder);
        self.images_cell_plan(finder);
    }

    /// The trial's Use the Classical Way, or Keep InstanSeg.
    pub fn images_use_finder(&self, finder: CellFinder) {
        let changed = self.cells_with(|c| c.settings.finder != finder);
        self.cells_update(|c| {
            c.settings.finder = finder;
            c.settings_set = true;
        });
        if changed {
            self.images_cell_plan(finder);
        }
    }

    /// Cellpose's Cancel: Change… goes back to the finder in use.
    pub fn images_cellpose_cancel(&self) {
        let finder = self.cells_with(|c| c.settings.finder);
        let finder = if finder == CellFinder::Cellpose {
            CellFinder::InstanSeg
        } else {
            finder
        };
        self.cells_update(|c| {
            c.cellpose = false;
            if let Some(d) = c.change.as_mut() {
                d.finder = finder;
            }
        });
        self.images_cell_plan(finder);
    }

    /// The trial's outlines: InstanSeg's, or the classical way's.
    pub fn images_show_classical(&self, on: bool) {
        self.cells_update(|c| c.show_classical = on);
    }

    /// Run Again's question in the footer's row (question 508), or its
    /// Cancel.
    pub fn images_find_again_ask(&self, on: bool) {
        self.cells_update(|c| c.find_again = on);
    }

    /// The find job's rows (`image_cell_progress`).
    pub(super) fn images_cell_progress(&self) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let read = daemon.call::<Option<CellProgress>>(Call::ImageCellProgress {
            project: project.clone(),
        });
        let wb = self.clone();
        self.task(async move {
            if let Ok(progress) = read.await
                && wb.project_path().as_deref() == Some(&project)
            {
                wb.cells_update(|c| c.progress = progress);
            }
        });
    }

    /// Change…: the settings in a draft.
    pub fn images_change_find(&self, open: bool) {
        let draft = open.then(|| {
            let settings = self.cells_with(|c| c.settings.clone());
            self.in_window(|| FindDraft::from(&settings, signal))
        });
        self.cells_update(|c| {
            c.change = draft;
            if !open {
                c.cellpose = false;
            }
        });
        // Cancel after another finder was picked: the review of the one in
        // use is read again.
        let (finder, reviewed) =
            self.cells_with(|c| (c.settings.finder, c.review.as_ref().map(|(f, _)| *f)));
        if !open && reviewed != Some(finder) {
            self.images_cell_plan(finder);
        }
    }

    /// Change…'s finder radio.
    pub fn images_change_finder(&self, finder: CellFinder) {
        self.cells_update(|c| {
            if let Some(d) = c.change.as_mut() {
                d.finder = finder;
            }
            c.cellpose = finder == CellFinder::Cellpose;
        });
        if !self.cells_with(|c| c.ready(finder)) {
            self.images_cell_plan(finder);
        }
    }

    pub fn images_edit_change(&self, edit: impl FnOnce(&mut FindDraft)) {
        self.cells_update(|c| {
            if let Some(d) = c.change.as_mut() {
                edit(d);
            }
        });
    }

    /// Change…'s Apply: `Err` says what to fix.
    pub fn images_apply_find(&self) -> Result<(), String> {
        let applied = self.cells_with(|c| {
            c.change
                .as_ref()
                .map(|d| d.settings(&c.settings))
                .unwrap_or(Err(String::new()))
        })?;
        self.cells_update(|c| {
            c.settings = applied;
            c.settings_set = true;
            c.change = None;
        });
        Ok(())
    }

    // ---- Check the cells ------------------------------------------------------

    /// Remove (cells) or a region left out, in one field.
    pub fn images_edit_cells(&self, field: String, corrections: Vec<CellCorrection>) {
        self.images_save(
            move |project, revision| Call::EditImageCells {
                project,
                revision,
                field,
                corrections,
            },
            None,
        );
    }

    /// Check the cells' Continue, with Count a Few by Hand's clicks.
    pub fn images_confirm_cells(&self) {
        let (patches, done) = self.guide.images.with_untracked(|g| {
            let patches = self
                .guided_analysis()
                .map(|a| facts::check(&a).manual_patches)
                .unwrap_or_default();
            (patches, g.cells.hand_done.clone())
        });
        let hand_counts: Vec<HandCount> = done
            .map(|marks| {
                patches
                    .into_iter()
                    .zip(marks)
                    .map(|(patch, marks)| HandCount { patch, marks })
                    .collect()
            })
            .unwrap_or_default();
        self.images_save(
            move |project, revision| Call::ConfirmImageCells {
                project,
                revision,
                hand_counts,
            },
            Some(sandhill_proto::GuidedStepId::PositiveCells),
        );
    }

    /// What Check the cells shows open under its rows.
    pub fn images_check_detail(&self, detail: Option<super::cells::CheckDetail>) {
        self.cells_update(|c| c.check_detail = detail);
    }

    /// A click on the patch being counted, in the field's pixels: a mark,
    /// or one within `near` pixels taken back.
    pub fn images_hand_mark(&self, x: f64, y: f64, near: f64) {
        self.cells_update(|c| {
            let Some(hand) = c.hand.as_mut() else {
                return;
            };
            let Some(marks) = hand.marks.get_mut(hand.patch) else {
                return;
            };
            match marks
                .iter()
                .position(|m| (m[0] - x).hypot(m[1] - y) <= near)
            {
                Some(i) => {
                    marks.remove(i);
                }
                None => marks.push([x, y]),
            }
        });
    }

    /// Count a Few by Hand's Undo: the last mark on this patch.
    pub fn images_hand_undo(&self) {
        self.cells_update(|c| {
            if let Some(hand) = c.hand.as_mut()
                && let Some(marks) = hand.marks.get_mut(hand.patch)
            {
                marks.pop();
            }
        });
    }

    /// Next Patch, or (on the last) the counts kept for Continue.
    pub fn images_hand_next(&self) {
        self.cells_update(|c| {
            let Some(hand) = c.hand.as_mut() else {
                return;
            };
            if hand.patch + 1 < hand.marks.len() {
                hand.patch += 1;
            } else {
                c.hand_done = c.hand.take().map(|h| h.marks);
            }
        });
    }

    /// Count a Few by Hand: starts on the first patch, or ends.
    pub fn images_hand_count(&self, on: bool) {
        let patches = self
            .guided_analysis()
            .map(|a| facts::check(&a).manual_patches.len())
            .unwrap_or(0);
        self.cells_update(|c| {
            if on {
                c.hand_done = None;
            }
            c.hand = on.then(|| super::cells::HandCount {
                patch: 0,
                marks: vec![Vec::new(); patches],
            });
        });
    }

    // ---- Positive cells -------------------------------------------------------

    /// The lines read (suggestions, histograms, examples), with the lines
    /// set so far.
    pub fn images_lines(&self) {
        let (Some(daemon), Some(project), Some(revision)) =
            (self.daemon(), self.project_path(), self.images_revision())
        else {
            return;
        };
        let (hidden, thresholds) = self.cells_with(|c| (c.groups_hidden, drafts_of(c)));
        self.cells_update(|c| c.loading_lines = true);
        let read = daemon.call::<Vec<MarkerLine>>(Call::ImageThresholds {
            project: project.clone(),
            revision,
            groups_hidden: Some(hidden),
            thresholds,
        });
        let wb = self.clone();
        self.task(async move {
            let read = read.await.map_err(|err| format!("{err:#}"));
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            wb.cells_update(|c| {
                c.loading_lines = false;
                c.lines = Some(read);
            });
        });
    }

    /// The found cells: a snapshot of the cells table and each field's
    /// nucleus sizes (`read_image_found_cells`).
    pub fn images_found_cells(&self, key: u64) {
        let (Some(daemon), Some(project), Some(revision)) =
            (self.daemon(), self.project_path(), self.images_revision())
        else {
            return;
        };
        self.cells_update(|c| c.found_for = Some(key));
        let read = daemon.call::<sandhill_proto::ImageFoundCells>(Call::ReadImageFoundCells {
            project: project.clone(),
            revision,
        });
        let wb = self.clone();
        self.task(async move {
            let read = read.await.map_err(|err| format!("{err:#}"));
            if wb.project_path().as_deref() == Some(&project) {
                wb.cells_update(|c| c.found = Some(read));
            }
        });
    }

    /// Each sample's shares from the saved lines (`read_image_sample_shares`).
    pub fn images_sample_shares(&self) {
        let (Some(daemon), Some(project), Some(revision)) =
            (self.daemon(), self.project_path(), self.images_revision())
        else {
            return;
        };
        self.cells_update(|c| c.shares = Some(Ok(Vec::new())));
        let read = daemon.call::<Vec<facts::SampleShare>>(Call::ReadImageSampleShares {
            project: project.clone(),
            revision,
        });
        let wb = self.clone();
        self.task(async move {
            let read = read.await.map_err(|err| format!("{err:#}"));
            if wb.project_path().as_deref() == Some(&project) {
                wb.cells_update(|c| c.shares = Some(read));
            }
        });
    }

    /// A marker's line moved or typed (method manual), or set back to the
    /// suggestion (`None`).
    pub fn images_set_line(&self, channel: u32, draft: Option<LineDraft>) {
        self.cells_update(|c| match draft {
            Some(d) => {
                c.drafts.insert(channel, d);
            }
            None => {
                c.drafts.remove(&channel);
            }
        });
    }

    /// Each sample's stand-in name while a positive line is set with the
    /// group names hidden, so the image view, its strip and its tab can't
    /// tell the groups either (tracked; none otherwise).
    pub fn images_hidden_names(
        &self,
        project: &str,
    ) -> Option<std::collections::BTreeMap<String, String>> {
        let (hidden, editing, setting, mine) = self.guide.images.with(|g| {
            (
                g.cells.groups_hidden,
                g.cells.editing_lines,
                g.cells.lines.is_some(),
                g.project.as_deref() == Some(project),
            )
        });
        if !hidden || !setting || !mine {
            return None;
        }
        let analysis = self.with_quick(|q| q.analysis.clone()).flatten()?;
        let saved =
            crate::quick::guided::step(&analysis, sandhill_proto::GuidedStepId::PositiveCells)
                .is_some_and(|s| crate::quick::guided::finished(s.status))
                && !facts::positive(&analysis).thresholds.is_empty();
        if saved && !editing {
            return None;
        }
        let names = facts::check(&analysis).blind_samples;
        (!names.is_empty()).then_some(names)
    }

    /// Show Group Names: the lines read again with the names.
    pub fn images_groups_hidden(&self, hidden: bool) {
        self.cells_update(|c| c.groups_hidden = hidden);
        self.images_lines();
    }

    /// Positive cells' Continue: every line saved, with the double-positive
    /// share's denominator (question 513: the first marker's positives).
    pub fn images_save_lines(&self) -> Result<(), String> {
        let (thresholds, hidden, double) = self.cells_with(|c| {
            if c.dab_bands.is_some() {
                return Ok((
                    vec![CellThreshold {
                        channel: 1,
                        value: 1.,
                        method: sandhill_proto::CellThresholdMethod::Manual,
                    }],
                    true,
                    None,
                ));
            }
            let lines = match &c.lines {
                Some(Ok(lines)) => lines,
                _ => return Err("The lines are still being read.".to_string()),
            };
            let mut thresholds = Vec::new();
            for line in lines {
                let t = match c.drafts.get(&line.channel) {
                    Some(d) => CellThreshold {
                        channel: line.channel,
                        value: d.value,
                        method: d.method,
                    },
                    None => match line.suggestion {
                        Some(value) if !line.weak => CellThreshold {
                            channel: line.channel,
                            value,
                            method: line.method,
                        },
                        _ => {
                            return Err(format!(
                                "Set {}’s line: drag it on the histogram or type a value.",
                                line.label
                            ));
                        }
                    },
                };
                thresholds.push(t);
            }
            let double = (lines.len() >= 2).then(|| {
                c.double.clone().unwrap_or(DoublePositive {
                    channels: [lines[0].channel, lines[1].channel],
                    denominator: Default::default(),
                })
            });
            Ok((thresholds, c.groups_hidden, double))
        })?;
        let dab_bands = self
            .cells_with(|c| c.dab_bands)
            .map(|bands| {
                let [m, s] =
                    bands.map(|b| b.get_untracked().trim().parse::<f64>().unwrap_or(f64::NAN));
                if !s.is_finite()
                    || !thresholds
                        .first()
                        .is_some_and(|t| t.value > 0. && t.value < m && m < s)
                {
                    return Err(
                        "Use increasing lines: positive above zero, then moderate, then strong."
                            .to_string(),
                    );
                }
                Ok([m, s])
            })
            .transpose()?;
        self.cells_update(|c| c.editing_lines = false);
        self.images_save(
            move |project, revision| Call::SaveImageThresholds {
                dab_bands,
                project,
                revision,
                groups_hidden: hidden,
                thresholds,
                double_positive: double,
            },
            None,
        );
        Ok(())
    }

    // ---- Compare groups and the report ----------------------------------------

    /// The measures to compare, their defaults and the R packages.
    pub fn images_compare_plan(&self) {
        let (Some(daemon), Some(project), Some(revision)) =
            (self.daemon(), self.project_path(), self.images_revision())
        else {
            return;
        };
        let read = daemon.call::<ComparisonPlan>(Call::PlanImageComparison {
            project: project.clone(),
            revision,
        });
        let wb = self.clone();
        self.task(async move {
            let read = read.await.map_err(|err| format!("{err:#}"));
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            // By the names its groups have now, as the record has them.
            let last = wb.guided_analysis().and_then(|analysis| {
                let last = facts::compare(&analysis).comparison?;
                let imaging = analysis.imaging.as_deref()?;
                Some(super::cells::chosen_now(&imaging.compared, imaging, last))
            });
            wb.cells_update(|c| {
                // The last comparison's settings, else the plan's defaults.
                if !c.compare_read {
                    if let Some(last) = &last {
                        c.adjustment = last.adjustment;
                        // Change…'s choices, as the comparison ran.
                        if last.test == sandhill_proto::ImageGroupTest::MixedModel {
                            c.test = sandhill_proto::ImageGroupTest::MixedModel;
                        }
                        c.engine = super::cells::EngineChoice {
                            compare: last.compare,
                            pairs: if last.compare == sandhill_proto::CompareWith::Pairs {
                                last.pairs.clone()
                            } else {
                                Vec::new()
                            },
                            compare_as: last.compare_as,
                            test: last.engine_test,
                            correction: last.correction.clone(),
                        };
                        c.figure = last.figure.clone();
                        c.min_fields = last.min_fields;
                        c.min_cells = last.min_cells;
                        if !last.region_pairs.is_empty() || !last.within_regions.is_empty() {
                            c.region_pairs = Some(last.region_pairs.clone());
                            c.within_regions = last.within_regions.clone();
                        }
                        c.compare_read = true;
                    } else if let Ok(plan) = &read {
                        c.adjustment = plan.defaults.adjustment;
                        c.min_fields = plan.defaults.min_fields;
                        c.min_cells = plan.defaults.min_cells;
                        c.compare_read = true;
                    }
                }
                if c.measures.is_none()
                    && let Ok(plan) = &read
                {
                    c.measures = Some(
                        plan.measures
                            .iter()
                            .filter(|m| m.selected)
                            .map(|m| m.id.clone())
                            .collect(),
                    );
                }
                c.plan = Some(read);
            });
        });
    }

    /// A measure ticked or unticked; a brightness measure ticked after
    /// Test Anyway… also goes into `test_anyway` (question 516).
    pub fn images_tick_measure(&self, id: String, on: bool, anyway: bool) {
        self.cells_update(|c| {
            let order: Vec<String> = match &c.plan {
                Some(Ok(p)) => p.measures.iter().map(|m| m.id.clone()).collect(),
                _ => Vec::new(),
            };
            let mut ticked = c.measures.clone().unwrap_or_default();
            ticked.retain(|m| *m != id);
            if on {
                ticked.push(id.clone());
            }
            ticked.sort_by_key(|m| order.iter().position(|o| o == m));
            c.measures = Some(ticked);
            c.test_anyway.retain(|m| *m != id);
            if on && anyway {
                c.test_anyway.push(id.clone());
            }
            c.anyway_asked = None;
        });
    }

    /// What Compare groups can do with the named regions (question 541).
    pub fn images_region_options(&self) -> facts::RegionOptions {
        let Some(analysis) = self.guided_analysis() else {
            return facts::RegionOptions::default();
        };
        let order: Vec<String> = super::area_facts::regions(&analysis)
            .into_iter()
            .filter(|r| !r.exclude)
            .map(|r| r.name)
            .collect();
        self.guide.images.with_untracked(|g| {
            let (Some(imaging), Some(Ok(plan))) = (g.imaging.as_ref(), g.cells.plan.as_ref())
            else {
                return facts::RegionOptions::default();
            };
            facts::region_options(&order, &facts::group_names(imaging), &plan.region_groups)
        })
    }

    /// Two regions compared within the same samples, ticked or not.
    pub fn images_region_pair(&self, pair: [String; 2], on: bool) {
        let options = self.images_region_options();
        self.cells_update(|c| {
            let (mut pairs, _) =
                facts::region_choice(&options, c.region_pairs.as_deref(), &c.within_regions);
            pairs.retain(|p| *p != pair);
            if on {
                pairs.push(pair);
            }
            c.region_pairs = Some(pairs);
        });
    }

    /// The groups compared inside a region every group has, or not.
    pub fn images_within_region(&self, region: String, on: bool) {
        self.cells_update(|c| {
            c.within_regions.retain(|r| *r != region);
            if on {
                c.within_regions.push(region);
            }
        });
    }

    /// Compare groups' Change… opened (its two boxes filled with what a
    /// sample needs now) or closed, keeping what was typed.
    pub fn images_compare_change(&self, open: bool) {
        if open {
            let (fields, cells) = self.cells_with(|c| (c.min_fields, c.min_cells));
            // A pair that can't be compared has no box to untick.
            let there = self.guide.images.with_untracked(|g| {
                let imaging = g.imaging.as_ref();
                imaging.map_or_else(Vec::new, |i| g.cells.engine.pairs_there(i))
            });
            let floors = self.in_window(|| {
                (
                    signal(fields.to_string()),
                    signal(crate::quick::guided::count(u64::from(cells))),
                )
            });
            self.cells_update(|c| {
                c.floors = Some(floors);
                c.draft = Some(super::cells::ImageDraft {
                    engine: super::cells::EngineChoice {
                        pairs: there,
                        ..c.engine.clone()
                    },
                    every_field: c.test == sandhill_proto::ImageGroupTest::MixedModel,
                    adjustment: c.adjustment,
                });
                c.compare_change = true;
            });
        } else {
            // Cancel: nothing changes.
            self.cells_update(|c| {
                c.floors = None;
                c.draft = None;
                c.compare_change = false;
            });
        }
    }

    /// The SuperPlots' Options…: a dialog over the window (Q1378), opened
    /// on the SuperPlot `figure` (its name and picture), with every
    /// SuperPlot's options as they are; or closed.
    pub fn images_figure_options(
        &self,
        figure: Option<(String, String, usize)>,
        groups: Vec<String>,
    ) {
        let Some((label, file, superplots)) = figure else {
            self.guide.image_options.set(None);
            return;
        };
        let now = self.cells_with(|c| c.figure.clone().unwrap_or_default());
        let words = self.in_window(|| super::cells::FigureWords {
            title: signal(now.title.clone().unwrap_or_default()),
            axis: signal(now.axis_name.clone().unwrap_or_default()),
            names: groups
                .iter()
                .map(|g| {
                    (
                        g.clone(),
                        signal(now.names.get(g).cloned().unwrap_or_default()),
                    )
                })
                .collect(),
        });
        let opened = self
            .guide
            .image_options
            .with_untracked(|o| o.as_ref().map_or(0, |o| o.opened))
            + 1;
        self.guide
            .image_options
            .set(Some(super::cells::ImageOptions {
                opened,
                drawn: untracked(|| words.with_words(now.clone())),
                draft: now,
                words,
                label,
                file,
                superplots,
                preview: None,
                drawing: false,
                note: None,
            }));
    }

    /// A choice in Options…: nothing draws until Preview or Keep.
    pub fn images_figure_draft(
        &self,
        change: impl FnOnce(&mut sandhill_proto::GroupFigureOptions),
    ) {
        self.guide.image_options.update(|o| {
            if let Some(o) = o.as_mut() {
                change(&mut o.draft);
            }
        });
    }

    /// The options chosen, the words typed in.
    fn images_figure_chosen(&self) -> Option<(sandhill_proto::GroupFigureOptions, u64)> {
        self.guide.image_options.with_untracked(|o| {
            o.as_ref()
                .map(|o| (untracked(|| o.words.with_words(o.draft.clone())), o.opened))
        })
    }

    /// Preview: every SuperPlot drawn again with the options chosen into
    /// the previews' folder (the numbers the same), the one pressed shown;
    /// nothing is kept.
    pub fn images_figure_preview(&self) {
        let Some(daemon) = self.daemon() else {
            return;
        };
        let Some((chosen, opened)) = self.images_figure_chosen() else {
            return;
        };
        if self
            .guide
            .image_options
            .with_untracked(|o| o.as_ref().is_some_and(|o| o.drawing))
        {
            return;
        }
        let Some((project, revision, mut comparison, allow)) = self.images_comparison() else {
            return;
        };
        comparison.figure = Some(chosen.clone());
        self.guide.image_options.update(|o| {
            if let Some(o) = o.as_mut() {
                o.drawing = true;
                o.note = None;
            }
        });
        let call = daemon.call::<Vec<sandhill_proto::GuidedFigure>>(Call::PreviewImageSuperPlots {
            project: project.clone(),
            revision,
            comparison,
            allow_scheduler_node: allow,
        });
        let wb = self.clone();
        self.task(async move {
            let drawn = match call.await {
                Ok(figures) => {
                    let label = wb
                        .guide
                        .image_options
                        .with_untracked(|o| o.as_ref().map(|o| o.label.clone()))
                        .unwrap_or_default();
                    match figures
                        .iter()
                        .find(|f| f.label == label)
                        .or(figures.first())
                    {
                        Some(f) => crate::guide::figures::read_picture(
                            &daemon,
                            format!("{}/{}", project.trim_end_matches('/'), f.file),
                        )
                        .await
                        .map_err(|e| e.to_string()),
                        None => Err("R drew no SuperPlot.".to_string()),
                    }
                }
                Err(err) => Err(format!("{err:#}")),
            };
            wb.guide.image_options.update(|o| {
                let Some(o) = o.as_mut().filter(|o| o.opened == opened) else {
                    return;
                };
                o.drawing = false;
                match drawn {
                    Ok(url) => {
                        o.preview = Some(url);
                        o.drawn = chosen;
                    }
                    Err(err) => o.note = Some(err),
                }
            });
        });
    }

    /// Keep (Draw Again until Q1378): the options become the SuperPlots',
    /// drawn again with the groups compared again (the same numbers).
    pub fn images_figure_use(&self) {
        let Some((chosen, _)) = self.images_figure_chosen() else {
            return;
        };
        self.guide.image_options.set(None);
        self.cells_update(|c| c.figure = Some(chosen.clone()));
        self.images_compare();
    }

    /// Change…'s draft, changed while it is open.
    pub fn images_draft(&self, change: impl FnOnce(&mut super::cells::ImageDraft)) {
        self.cells_update(|c| {
            if let Some(d) = &mut c.draft {
                change(d);
            }
        });
    }

    /// Use This Test: Change…'s draft becomes the comparison's settings,
    /// and the groups are compared again with it.
    pub fn images_compare_use(&self) {
        let Some(draft) = self.cells_with(|c| c.draft.clone()) else {
            return;
        };
        self.images_compare_floors();
        self.cells_update(|c| {
            c.engine = draft.engine.clone();
            c.test = if draft.every_field {
                sandhill_proto::ImageGroupTest::MixedModel
            } else {
                sandhill_proto::ImageGroupTest::Automatic
            };
            c.adjustment = draft.adjustment;
            c.floors = None;
            c.draft = None;
            c.compare_change = false;
        });
        self.images_compare();
    }

    /// Change…'s two boxes read into what a sample needs; a box that isn't
    /// a whole number keeps the last value.
    pub fn images_compare_floors(&self) {
        let Some((fields, cells)) = self.cells_with(|c| c.floors) else {
            return;
        };
        let read = |s: Signal<String>| {
            s.get_untracked()
                .trim()
                .replace([',', ' ', '\u{a0}', '\u{202f}'], "")
                .parse::<u32>()
                .ok()
        };
        let (f, n) = (read(fields), read(cells));
        self.cells_update(|c| {
            if let Some(f) = f {
                c.min_fields = f;
            }
            if let Some(n) = n {
                c.min_cells = n;
            }
        });
    }

    /// Compare the Groups: the R job, with the matched-experiments column
    /// (question 515: blocked ANOVA then Dunnett's for three or more).
    pub fn images_compare(&self) {
        let Some((project, revision, comparison, allow)) = self.images_comparison() else {
            return;
        };
        crate::missing_packages::guide_ran(self, sandhill_proto::GuidedStepId::CompareGroups);
        self.images_start(
            Work::Compare,
            Call::CompareImageGroups {
                project,
                revision,
                comparison,
                allow_scheduler_node: allow,
                author: super::super::ai_work::attribution(
                    self,
                    sandhill_proto::GuidedStepId::CompareGroups,
                )
                .0,
            },
        );
    }

    /// The R packages Compare groups last stopped for, from its log.
    pub fn images_compare_missing(&self) -> Vec<String> {
        self.guide.images.with_untracked(|g| match &g.failed {
            Some((Work::Compare, log)) => crate::missing_packages::named_missing(log),
            _ => Vec::new(),
        })
    }

    /// Compare groups stopped for R packages that are installed now
    /// (`missing_packages`): its stop goes, so Compare Groups can run.
    pub fn images_compare_packages_there(&self, installed: &[String]) {
        let covered = self.guide.images.with_untracked(|g| match &g.failed {
            Some((Work::Compare, log)) => {
                let named = crate::missing_packages::named_missing(log);
                !named.is_empty() && named.iter().all(|name| installed.contains(name))
            }
            _ => false,
        });
        if covered {
            self.images_update(|g| g.failed = None);
        }
    }

    /// What Compare groups runs with now: the project, the revision, the
    /// comparison and whether the node allows image work.
    fn images_comparison(&self) -> Option<(String, u64, ImageComparison, bool)> {
        let (Some(project), Some(revision)) = (self.project_path(), self.images_send_revision())
        else {
            return None;
        };
        self.images_compare_floors();
        let options = self.images_region_options();
        let (comparison, allow) = self.guide.images.with_untracked(|g| {
            let (region_pairs, within_regions) = facts::region_choice(
                &options,
                g.cells.region_pairs.as_deref(),
                &g.cells.within_regions,
            );
            let pair_factor = g
                .imaging
                .as_ref()
                .and_then(|i| i.samples.batch_factor.clone());
            let engine = &g.cells.engine;
            let engine = match &g.imaging {
                Some(imaging) => engine.as_run(imaging),
                None => engine.clone(),
            };
            (
                ImageComparison {
                    test: g.cells.test,
                    pair_factor,
                    measures: g.cells.measures.clone(),
                    test_anyway: g.cells.test_anyway.clone(),
                    adjustment: g.cells.adjustment,
                    min_fields: g.cells.min_fields,
                    min_cells: g.cells.min_cells,
                    region_pairs,
                    within_regions,
                    compare: engine.compare,
                    pairs: engine.pairs,
                    engine_test: engine.test,
                    correction: engine.correction,
                    compare_as: engine.compare_as,
                    figure: g.cells.figure.clone(),
                    ..ImageComparison::default()
                },
                g.allow_node,
            )
        });
        Some((project, revision, comparison, allow))
    }

    /// Write the Report, with the fields chosen by eye if any (question
    /// 517: else the field nearest each group's median).
    pub fn images_report(&self) {
        let (Some(project), Some(revision)) = (self.project_path(), self.images_send_revision())
        else {
            return;
        };
        let (fields, allow, chosen) = self.guide.images.with_untracked(|g| {
            (
                g.cells.choose.clone().unwrap_or_default(),
                g.allow_node,
                g.areas.report_vessels,
            )
        });
        let vessels = self
            .guided_analysis()
            .and_then(|a| super::area_facts::report_vessels(&a, chosen));
        self.cells_update(|c| c.choose = None);
        // The HTML made before is of the report written before.
        self.update_quick(|q| q.report = None);
        self.images_start(
            Work::Report,
            match vessels {
                Some(channel) => Call::ReportImagePaper {
                    project,
                    revision,
                    fields,
                    vessel_channel: Some(channel),
                    allow_scheduler_node: allow,
                },
                None => Call::ReportImageCells {
                    project,
                    revision,
                    fields,
                    allow_scheduler_node: allow,
                },
            },
        );
    }
}

/// Each Channels row's Measure from the saved choices: rows not in the
/// list are not measured; before any save, every row is a guess.
pub fn measure_of(saved: Option<&[CellMarkerUse]>, rows: usize) -> Vec<Measure> {
    (0..rows)
        .map(|i| match saved {
            None => Measure::Guess,
            Some(list) => Measure::Chosen(
                list.iter()
                    .find(|m| m.channel as usize == i)
                    .map(|m| m.compartment),
            ),
        })
        .collect()
}

/// The lines set by hand so far, for `image_thresholds`.
fn drafts_of(c: &CellsGuide) -> Vec<CellThreshold> {
    c.drafts
        .iter()
        .map(|(channel, d)| CellThreshold {
            channel: *channel,
            value: d.value,
            method: d.method,
        })
        .collect()
}

/// The markers measured, from Channels' rows and their Measure (a guess
/// counts as chosen once continued).
pub fn markers_chosen(rows: &[super::ChannelRow], measure: &[Measure]) -> Vec<CellMarkerUse> {
    rows.iter()
        .enumerate()
        .filter(|(_, row)| row.use_as == ImageChannelUse::Marker)
        .filter_map(|(i, row)| {
            let m = measure.get(i).copied().unwrap_or(Measure::Guess);
            let (compartment, _) = m.resolved(&row.marker.get_untracked());
            compartment.map(|compartment| CellMarkerUse {
                channel: i as u32,
                compartment,
            })
        })
        .collect()
}
