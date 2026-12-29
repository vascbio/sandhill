//! The workbench's side of the RT-qPCR Guide: the record read when the
//! analysis opens and again after every change, and each change sent to
//! the device with the latest revision (a stale one is refused there and
//! the record read again).

use nsh_core::prelude::*;
use sandhill_proto::bench_samples::comparison_now;
use sandhill_proto::{
    Call, GuidedAnalysis, GuidedQpcr, GuidedStepId, ImageSample, ImageSampleUnit, ImageSamples,
    QpcrColumnRole, QpcrEfficiency, QpcrLeftOut, QpcrPlateAnswer, QpcrReplicates, QpcrRole,
    QpcrTableAnswer, QpcrTableLayout, QpcrTargetChoice, QpcrTargetKind, QpcrWellEdit,
};

use super::pages::parse_layout_on;
use super::select;
use super::{Asking, ColourBy, Efficiency, QpcrGuide, SampleRow, TargetRow};
use crate::workbench::Workbench;

/// What runs once a change went through and the record was read again.
pub(crate) type After = Box<dyn FnOnce(&Workbench)>;

impl Workbench {
    pub(crate) fn qpcr_update(&self, f: impl FnOnce(&mut QpcrGuide)) {
        self.guide.qpcr.update(f);
    }

    /// The record was read: its RT-qPCR part and fresh drafts.
    pub fn qpcr_open(&self, analysis: &GuidedAnalysis) {
        let Some(project) = self.project_path() else {
            return;
        };
        let fresh = self
            .guide
            .qpcr
            .with_untracked(|g| g.project.as_deref() != Some(project.as_str()));
        if fresh {
            self.guide.qpcr.set(QpcrGuide {
                project: Some(project),
                ..QpcrGuide::default()
            });
        }
        self.qpcr_take(analysis);
        if self.with_quick_untracked(|q| q.step_open.is_none()) == Some(true) {
            self.update_quick(|q| q.step_open = super::super::open_step(analysis, None));
        }
    }

    pub(crate) fn qpcr_take(&self, analysis: &GuidedAnalysis) {
        let Some(qpcr) = analysis.qpcr.as_deref().cloned() else {
            return;
        };
        let same = self
            .guide
            .qpcr
            .with_untracked(|g| g.revision() == Some(qpcr.revision));
        if same {
            return;
        }
        let (plate_targets, targets, samples) = self.in_window(|| {
            (
                plate_fields(&qpcr),
                target_rows(&qpcr),
                sample_rows(&qpcr.samples),
            )
        });
        self.qpcr_update(|g| {
            g.edits = qpcr.edits.clone();
            g.plate_targets = plate_targets;
            g.targets = targets;
            g.unit = qpcr.samples.unit;
            g.samples = samples;
            g.plate = g.plate.min(qpcr.plates.len().saturating_sub(1));
            let wells: Vec<String> = qpcr
                .plates
                .get(g.plate)
                .map(|p| p.wells.iter().map(|w| w.well.clone()).collect())
                .unwrap_or_default();
            g.selected.retain(|w| wells.contains(w));
            // A comparison being chosen goes on with its groups' names now.
            if let (Some(before), Some(chosen)) = (&g.qpcr, g.changing.take()) {
                let (then, now) = (before.bench_samples(), qpcr.bench_samples());
                g.changing = Some(comparison_now(&then, &now, chosen));
            }
            g.qpcr = Some(qpcr);
        });
    }

    /// Reads the record again, then opens `then`.
    pub(crate) fn qpcr_reload(&self, then: Option<GuidedStepId>) {
        self.qpcr_reload_after(then, None);
    }

    /// Reads the record again, opens `then`, and runs `after`.
    fn qpcr_reload_after(&self, then: Option<GuidedStepId>, after: Option<After>) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let read = daemon.call::<GuidedAnalysis>(Call::GuidedRead {
            project: project.clone(),
        });
        let wb = self.clone();
        self.task(async move {
            let read = read.await;
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            match read {
                Ok(mut analysis) => {
                    analysis.add_missing_steps();
                    wb.update_quick(|q| q.analysis = Some(analysis.clone()));
                    wb.qpcr_take(&analysis);
                    if let Some(next) = then {
                        wb.update_quick(|q| q.step_open = Some(next));
                    }
                    if let Some(after) = after {
                        after(&wb);
                    }
                }
                Err(err) => wb.qpcr_update(|g| g.error = Some(format!("{err:#}"))),
            }
        });
    }

    /// Sends a change with the latest revision; the record is read again
    /// either way (a refused revision gets the latest).
    fn qpcr_send(&self, call: impl FnOnce(String, u64) -> Call, then: Option<GuidedStepId>) {
        self.qpcr_send_after(call, then, None);
    }

    /// As `qpcr_send`, running `after` once the record is read again
    /// after the change went through.
    pub(crate) fn qpcr_send_after(
        &self,
        call: impl FnOnce(String, u64) -> Call,
        then: Option<GuidedStepId>,
        after: Option<After>,
    ) {
        let (Some(daemon), Some(project), Some(revision)) = (
            self.daemon(),
            self.project_path(),
            self.guide.qpcr.with_untracked(QpcrGuide::revision),
        ) else {
            return;
        };
        if self.guide.qpcr.with_untracked(|g| g.sending) {
            return;
        }
        self.qpcr_update(|g| {
            g.sending = true;
            g.error = None;
        });
        let sent = daemon.call::<GuidedQpcr>(call(project.clone(), revision));
        let wb = self.clone();
        self.task(async move {
            let sent = sent.await;
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            wb.qpcr_update(|g| g.sending = false);
            match sent {
                Ok(_) => wb.qpcr_reload_after(then, after),
                Err(err) => {
                    wb.qpcr_update(|g| g.error = Some(format!("{err:#}")));
                    wb.qpcr_reload(None);
                }
            }
        });
    }

    // ---- Your plates ---------------------------------------------------

    /// Your plates' answers as they stand, each plate's typed target in.
    fn qpcr_edits(&self) -> sandhill_proto::QpcrEdits {
        self.guide.qpcr.with_untracked(|g| {
            let mut edits = g.edits.clone();
            for (plate, field) in &g.plate_targets {
                let typed = field.get_untracked().trim().to_string();
                let answer = match edits.plates.iter_mut().find(|a| a.plate == *plate) {
                    Some(answer) => answer,
                    None => {
                        edits.plates.push(QpcrPlateAnswer {
                            plate: plate.clone(),
                            swap: None,
                            target: None,
                        });
                        edits.plates.last_mut().expect("just pushed")
                    }
                };
                answer.target = (!typed.is_empty()).then_some(typed);
            }
            edits
                .plates
                .retain(|a| a.swap.is_some() || a.target.is_some());
            edits
        })
    }

    fn qpcr_save_edits(&self, edit: impl FnOnce(&mut sandhill_proto::QpcrEdits)) {
        let mut edits = self.qpcr_edits();
        edit(&mut edits);
        self.qpcr_update(|g| g.edits = edits.clone());
        self.qpcr_send(
            move |project, revision| Call::SaveQpcrPlates {
                project,
                revision,
                edits,
                confirm: false,
            },
            None,
        );
    }

    /// Use the Plate Layout Again: the shown plate's wells take the
    /// layout's names back, the changes made here to them dropped.
    pub fn qpcr_plan_again(&self) {
        let Some(plate) = self.guide.qpcr.with_untracked(|g| {
            g.qpcr
                .as_ref()
                .and_then(|q| q.plates.get(g.plate))
                .map(|p| p.id.clone())
        }) else {
            return;
        };
        self.qpcr_save_edits(move |edits| edits.wells.retain(|e| e.plate != plate));
    }

    /// Calibrating between plates on or off (Q1161).
    pub fn qpcr_calibrate(&self, on: bool) {
        self.qpcr_save_edits(move |edits| edits.no_calibration = !on);
    }

    /// Swap Sample and Target (true) or Keep Them as Read (false), on
    /// every plate that waits for it (Q1044).
    pub fn qpcr_swap(&self, swap: bool) {
        let waiting: Vec<String> = self.guide.qpcr.with_untracked(|g| {
            g.qpcr
                .as_ref()
                .map(|q| {
                    q.plates
                        .iter()
                        .filter(|p| p.swap.is_some())
                        .map(|p| p.id.clone())
                        .collect()
                })
                .unwrap_or_default()
        });
        self.qpcr_save_edits(|edits| {
            for plate in waiting {
                match edits.plates.iter_mut().find(|a| a.plate == plate) {
                    Some(answer) if answer.swap.is_none() => answer.swap = Some(swap),
                    Some(_) => {}
                    None => edits.plates.push(QpcrPlateAnswer {
                        plate,
                        swap: Some(swap),
                        target: None,
                    }),
                }
            }
        });
    }

    /// Undo the Swap: every plate's swap asked again.
    pub fn qpcr_undo_swap(&self) {
        self.qpcr_save_edits(|edits| {
            for answer in &mut edits.plates {
                answer.swap = None;
            }
        });
    }

    /// A plate's typed target, saved.
    pub fn qpcr_save_targets_typed(&self) {
        self.qpcr_save_edits(|_| {});
    }

    pub fn qpcr_show_plate(&self, plate: usize) {
        self.qpcr_update(|g| {
            g.plate = plate;
            g.selected.clear();
            g.asking = None;
        });
    }

    pub fn qpcr_colour_by(&self, by: ColourBy) {
        self.qpcr_update(|g| g.colour_by = by);
    }

    /// A well pressed: in or out of the selection.
    pub fn qpcr_select(&self, well: String) {
        self.qpcr_update(|g| {
            g.selected = select::toggled(&g.selected, &well);
            if g.selected.is_empty() {
                g.asking = None;
            }
        });
    }

    /// A drag across the plate let go: the wells it spans that hold
    /// something, in place of the selection or, with ⌘, added to it
    /// (Q1347).
    pub fn qpcr_drag_select(&self, from: (u8, u32), to: (u8, u32), add: bool) {
        self.qpcr_update(|g| {
            let filled = shown_wells(g);
            g.selected = select::dragged(&filled, &g.selected, from, to, add);
            if g.selected.is_empty() {
                g.asking = None;
            }
        });
    }

    /// A row letter, a column number or the corner pressed: that line's
    /// wells join the selection, or leave it when all were in (Q1347).
    pub fn qpcr_select_line(&self, line: select::Line) {
        self.qpcr_update(|g| {
            let filled = shown_wells(g);
            g.selected = select::header_pressed(&filled, &g.selected, line);
            if g.selected.is_empty() {
                g.asking = None;
            }
        });
    }

    /// Select Them: the wells a note points at, on their plate.
    pub fn qpcr_select_wells(&self, plate: String, wells: Vec<String>) {
        self.qpcr_update(|g| {
            if let Some(at) = g
                .qpcr
                .as_ref()
                .and_then(|q| q.plates.iter().position(|p| p.id == plate))
            {
                g.plate = at;
            }
            g.selected = wells;
            g.asking = None;
        });
    }

    pub fn qpcr_clear_selection(&self) {
        self.qpcr_update(|g| {
            g.selected.clear();
            g.asking = None;
        });
    }

    /// Opens a question under the plate, its field filled with the guess:
    /// the target another plate melts like (Q1053), or the sample now.
    pub fn qpcr_ask(&self, asking: Option<Asking>) {
        let start = self.guide.qpcr.with_untracked(|g| {
            let qpcr = g.qpcr.as_ref()?;
            let plate = qpcr.plates.get(g.plate)?;
            match asking? {
                Asking::AnotherTarget => Some(
                    qpcr.other_targets
                        .iter()
                        .find(|o| {
                            o.plate == plate.id && o.wells.iter().any(|w| g.selected.contains(w))
                        })
                        .and_then(|o| o.guess.clone())
                        .unwrap_or_default(),
                ),
                Asking::Sample => plate
                    .wells
                    .iter()
                    .find(|w| g.selected.first() == Some(&w.well))
                    .map(|w| w.sample.clone()),
            }
        });
        let field = asking.map(|a| (a, self.in_window(|| signal(start.unwrap_or_default()))));
        self.qpcr_update(|g| g.asking = field);
    }

    /// Change N Wells: the open question's answer, for the selected wells.
    pub fn qpcr_change_wells(&self) {
        let Some((plate, wells, asking, value)) = self.guide.qpcr.with_untracked(|g| {
            let plate = g.qpcr.as_ref()?.plates.get(g.plate)?.id.clone();
            let (asking, field) = g.asking?;
            Some((plate, g.selected.clone(), asking, field.get_untracked()))
        }) else {
            return;
        };
        let value = value.trim().to_string();
        if value.is_empty() || wells.is_empty() {
            return;
        }
        self.qpcr_update(|g| {
            g.asking = None;
            g.selected.clear();
        });
        self.qpcr_save_edits(|edits| {
            edits.wells.push(QpcrWellEdit {
                plate,
                wells,
                sample: (asking == Asking::Sample).then(|| value.clone()),
                target: (asking == Asking::AnotherTarget).then_some(value),
                role: None,
                quantity: None,
                another_target: asking == Asking::AnotherTarget,
            })
        });
    }

    /// What the selected wells hold.
    pub fn qpcr_set_role(&self, role: QpcrRole) {
        let Some((plate, wells)) = self.guide.qpcr.with_untracked(|g| {
            Some((
                g.qpcr.as_ref()?.plates.get(g.plate)?.id.clone(),
                g.selected.clone(),
            ))
        }) else {
            return;
        };
        if wells.is_empty() {
            return;
        }
        self.qpcr_save_edits(|edits| {
            edits.wells.push(QpcrWellEdit {
                plate,
                wells,
                sample: None,
                target: None,
                role: Some(role),
                quantity: None,
                another_target: false,
            })
        });
    }

    /// Undo on a change by hand.
    pub fn qpcr_undo_edit(&self, at: usize) {
        self.qpcr_save_edits(|edits| {
            if at < edits.wells.len() {
                edits.wells.remove(at);
            }
        });
    }

    /// A table's answer as it stands: the person's, else the guess.
    fn qpcr_table(&self, plate: &str) -> Option<QpcrTableAnswer> {
        self.guide.qpcr.with_untracked(|g| {
            g.edits
                .tables
                .iter()
                .find(|t| t.plate == plate)
                .cloned()
                .or_else(|| {
                    g.qpcr
                        .as_ref()?
                        .plates
                        .iter()
                        .find(|p| p.id == plate)?
                        .table
                        .as_ref()
                        .map(|t| t.guess.clone())
                })
        })
    }

    fn qpcr_edit_table(&self, plate: String, edit: impl FnOnce(&mut QpcrTableAnswer)) {
        let Some(mut answer) = self.qpcr_table(&plate) else {
            return;
        };
        edit(&mut answer);
        self.qpcr_save_edits(|edits| {
            edits.tables.retain(|t| t.plate != plate);
            edits.tables.push(answer);
        });
    }

    pub fn qpcr_table_layout(&self, plate: String, layout: QpcrTableLayout) {
        self.qpcr_edit_table(plate, |t| {
            t.layout = layout;
            t.confirmed = false;
            if layout != QpcrTableLayout::PerReplicate {
                t.replicates = None;
            }
        });
    }

    pub fn qpcr_table_column(&self, plate: String, column: usize, role: QpcrColumnRole) {
        self.qpcr_edit_table(plate, |t| {
            if let Some(c) = t.columns.get_mut(column) {
                c.role = role;
                if role == QpcrColumnRole::Cq && t.layout == QpcrTableLayout::PerTarget {
                    c.target.get_or_insert_with(|| c.name.clone());
                }
            }
            t.confirmed = false;
        });
    }

    pub fn qpcr_table_replicates(&self, plate: String, replicates: QpcrReplicates) {
        self.qpcr_edit_table(plate, |t| t.replicates = Some(replicates));
    }

    /// Confirm the Columns (Q1054).
    pub fn qpcr_table_confirm(&self, plate: String) {
        self.qpcr_edit_table(plate, |t| t.confirmed = true);
    }

    /// Not a Plate: a spreadsheet in the folder set aside.
    pub fn qpcr_not_a_plate(&self, plate: String) {
        self.qpcr_update(|g| g.plate = 0);
        self.qpcr_save_edits(|edits| {
            if !edits.set_aside.contains(&plate) {
                edits.set_aside.push(plate);
            }
        });
    }

    pub fn qpcr_bring_back(&self, plate: String) {
        self.qpcr_save_edits(|edits| edits.set_aside.retain(|p| *p != plate));
    }

    /// Paste a Layout…: its field open, or closed.
    pub fn qpcr_paste(&self, open: bool) {
        let field = open.then(|| self.in_window(|| signal(String::new())));
        self.qpcr_update(|g| g.pasting = field);
    }

    /// The pasted layout, on the plate shown: each named well's sample, and
    /// the blanks named as such.
    pub fn qpcr_paste_apply(&self) {
        let Some((plate, size, text)) = self.guide.qpcr.with_untracked(|g| {
            let plate = g.qpcr.as_ref()?.plates.get(g.plate)?;
            Some((
                plate.id.clone(),
                plate.size.unwrap_or(96),
                g.pasting?.get_untracked(),
            ))
        }) else {
            return;
        };
        // A pasted plate-layout.tsv: the shown plate's planned rows.
        let number = self.guide.qpcr.with_untracked(|g| {
            let q = g.qpcr.as_ref()?;
            let id = &q.plates.get(g.plate)?.id;
            Some(
                q.from_plan
                    .iter()
                    .find(|(p, _)| p == id)
                    .map_or(g.plate as u32 + 1, |(_, n)| *n),
            )
        });
        match parse_layout_on(&text, size, number.unwrap_or(1)) {
            Ok(cells) => {
                self.qpcr_update(|g| g.pasting = None);
                self.qpcr_save_edits(|edits| {
                    for (well, sample, role) in cells {
                        edits.wells.push(QpcrWellEdit {
                            plate: plate.clone(),
                            wells: vec![well],
                            sample: Some(sample),
                            target: None,
                            role: Some(role),
                            quantity: None,
                            another_target: false,
                        });
                    }
                });
            }
            Err(problem) => self.qpcr_update(|g| g.error = Some(problem)),
        }
    }

    /// Continue on Your plates: refused by the device while anything waits.
    pub fn qpcr_continue_plates(&self) {
        let edits = self.qpcr_edits();
        self.qpcr_send(
            move |project, revision| Call::SaveQpcrPlates {
                project,
                revision,
                edits,
                confirm: true,
            },
            Some(GuidedStepId::Targets),
        );
    }

    /// Read Again: the exports read from `data/` once more.
    pub fn qpcr_read_again(&self) {
        self.qpcr_send(|project, _| Call::ReadQpcr { project }, None);
    }

    // ---- Targets -------------------------------------------------------

    pub fn qpcr_target_kind(&self, row: usize, kind: QpcrTargetKind) {
        self.qpcr_update(|g| {
            if let Some(r) = g.targets.get_mut(row) {
                r.kind = kind;
            }
        });
    }

    pub fn qpcr_target_efficiency(&self, row: usize, efficiency: Efficiency) {
        self.qpcr_update(|g| {
            if let Some(r) = g.targets.get_mut(row) {
                r.efficiency = efficiency;
            }
        });
    }

    pub fn qpcr_save_targets(&self) {
        let targets: Vec<QpcrTargetChoice> = self.guide.qpcr.with_untracked(|g| {
            g.targets
                .iter()
                .map(|r| QpcrTargetChoice {
                    target: r.target.clone(),
                    kind: r.kind,
                    efficiency: match r.efficiency {
                        Efficiency::NeedsChoice => QpcrEfficiency::NeedsChoice,
                        Efficiency::Assumed => QpcrEfficiency::Assumed,
                        Efficiency::Standards => QpcrEfficiency::Standards,
                        Efficiency::Typed => QpcrEfficiency::Typed {
                            percent: r
                                .percent
                                .get_untracked()
                                .trim()
                                .trim_end_matches('%')
                                .replace(',', ".")
                                .parse()
                                .unwrap_or(f64::NAN),
                            source: r.source.get_untracked().trim().to_string(),
                        },
                    },
                })
                .collect()
        });
        self.qpcr_send(
            move |project, revision| Call::SaveQpcrTargets {
                project,
                revision,
                targets,
            },
            Some(GuidedStepId::Samples),
        );
    }

    // ---- Your samples --------------------------------------------------

    pub fn qpcr_unit(&self, unit: ImageSampleUnit) {
        self.qpcr_update(|g| g.unit = Some(unit));
    }

    pub fn qpcr_keep(&self, row: usize, keep: bool) {
        self.qpcr_update(|g| {
            if let Some(r) = g.samples.get_mut(row) {
                r.keep = keep;
            }
        });
    }

    pub fn qpcr_save_samples(&self) {
        let samples = self.guide.qpcr.with_untracked(|g| {
            let saved = g
                .qpcr
                .as_ref()
                .map(|q| q.samples.clone())
                .unwrap_or_default();
            samples_of(&saved, g.unit, &g.samples)
        });
        self.qpcr_send(
            move |project, revision| Call::SaveQpcrSamples {
                project,
                revision,
                samples,
            },
            Some(GuidedStepId::WellChecks),
        );
    }

    // ---- Replicates and blanks -----------------------------------------

    /// Leave Out a Well…, asked in the well's row with its reason.
    pub fn qpcr_leave_out_ask(&self, plate: String, well: String, reason: String) {
        let field = self.in_window(|| signal(reason));
        self.qpcr_update(|g| g.leave_out = Some((plate, well, field)));
    }

    pub fn qpcr_leave_out_cancel(&self) {
        self.qpcr_update(|g| g.leave_out = None);
    }

    pub fn qpcr_leave_out(&self) {
        let Some((plate, well, reason)) = self.guide.qpcr.with_untracked(|g| {
            g.leave_out
                .as_ref()
                .map(|(p, w, r)| (p.clone(), w.clone(), r.get_untracked()))
        }) else {
            return;
        };
        let reason = reason.trim().to_string();
        if reason.is_empty() {
            self.qpcr_update(|g| g.error = Some(format!("Say why {well} is left out.")));
            return;
        }
        let mut left = self.guide.qpcr.with_untracked(|g| {
            g.qpcr
                .as_ref()
                .map(|q| q.left_out.clone())
                .unwrap_or_default()
        });
        left.retain(|l| !(l.plate == plate && l.well == well));
        left.push(QpcrLeftOut {
            plate,
            well,
            reason,
        });
        self.qpcr_update(|g| g.leave_out = None);
        self.qpcr_send_wells(left, false);
    }

    /// Bring Back: a well left out counts again.
    pub fn qpcr_restore(&self, plate: String, well: String) {
        let mut left = self.guide.qpcr.with_untracked(|g| {
            g.qpcr
                .as_ref()
                .map(|q| q.left_out.clone())
                .unwrap_or_default()
        });
        left.retain(|l| !(l.plate == plate && l.well == well));
        self.qpcr_send_wells(left, false);
    }

    /// Replicates and blanks' Continue: then Reference genes is worked
    /// out on the device and its figures drawn in R (phase 2).
    pub fn qpcr_continue_wells(&self) {
        let left_out = self.guide.qpcr.with_untracked(|g| {
            g.qpcr
                .as_ref()
                .map(|q| q.left_out.clone())
                .unwrap_or_default()
        });
        self.qpcr_send_after(
            move |project, revision| Call::SaveQpcrWells {
                project,
                revision,
                left_out,
                confirm: true,
            },
            None,
            Some(Box::new(|wb: &Workbench| {
                // The ticks a person chose before stay.
                let chosen = wb.guide.qpcr.with_untracked(|g| {
                    g.qpcr
                        .as_ref()
                        .and_then(|q| q.references.as_ref())
                        .and_then(|r| r.chosen.clone())
                });
                wb.qpcr_references(chosen, true);
            })),
        );
    }

    fn qpcr_send_wells(&self, left_out: Vec<QpcrLeftOut>, confirm: bool) {
        self.qpcr_send(
            move |project, revision| Call::SaveQpcrWells {
                project,
                revision,
                left_out,
                confirm,
            },
            None,
        );
    }
}

/// A field for each plate whose target is typed once: after a swap, a
/// file without targets, a table whose columns name none; filled with
/// the person's answer, else the guess from the file's name.
/// The shown plate's wells that hold something: those its export lists.
fn shown_wells(g: &QpcrGuide) -> Vec<String> {
    g.qpcr
        .as_ref()
        .and_then(|q| q.plates.get(g.plate))
        .map(|p| p.wells.iter().map(|w| w.well.clone()).collect())
        .unwrap_or_default()
}

fn plate_fields(qpcr: &GuidedQpcr) -> Vec<(String, Signal<String>)> {
    qpcr.plates
        .iter()
        .filter(|p| {
            p.swap.is_some()
                || p.needs_target
                || (p.table.is_some() && p.wells.iter().any(|w| w.target.is_empty()))
        })
        .map(|p| {
            let typed = qpcr
                .edits
                .plates
                .iter()
                .find(|a| a.plate == p.id)
                .and_then(|a| a.target.clone());
            (
                p.id.clone(),
                signal(typed.or_else(|| p.target_guess.clone()).unwrap_or_default()),
            )
        })
        .collect()
}

pub(super) fn target_rows(qpcr: &GuidedQpcr) -> Vec<TargetRow> {
    qpcr.targets
        .iter()
        .map(|t| {
            let (efficiency, percent, source) = match &t.efficiency {
                QpcrEfficiency::Standards if t.needs_efficiency() => {
                    (Efficiency::NeedsChoice, String::new(), String::new())
                }
                QpcrEfficiency::NeedsChoice => {
                    (Efficiency::NeedsChoice, String::new(), String::new())
                }
                QpcrEfficiency::Assumed => (Efficiency::Assumed, String::new(), String::new()),
                QpcrEfficiency::Standards => (Efficiency::Standards, String::new(), String::new()),
                QpcrEfficiency::Typed { percent, source } => (
                    Efficiency::Typed,
                    sandhill_proto::qpcr_half_up(*percent, 1),
                    source.clone(),
                ),
            };
            TargetRow {
                target: t.target.clone(),
                kind: t.kind,
                efficiency,
                percent: signal(percent),
                source: signal(source),
            }
        })
        .collect()
}

fn sample_rows(samples: &ImageSamples) -> Vec<SampleRow> {
    let group = samples
        .group_factor
        .clone()
        .unwrap_or_else(|| "group".into());
    let batch = samples
        .batch_factor
        .clone()
        .unwrap_or_else(|| "experiment".into());
    samples
        .rows
        .iter()
        .map(|r| SampleRow {
            sample: r.sample.clone(),
            keep: r.keep,
            group: signal(r.factors.get(&group).cloned().unwrap_or_default()),
            experiment: signal(r.factors.get(&batch).cloned().unwrap_or_default()),
        })
        .collect()
}

/// Your samples as they will be saved: what one sample is, each row's
/// group and experiment as typed.
pub fn samples_of(
    saved: &ImageSamples,
    unit: Option<ImageSampleUnit>,
    rows: &[SampleRow],
) -> ImageSamples {
    let group = saved.group_factor.clone().unwrap_or_else(|| "group".into());
    let batch = saved
        .batch_factor
        .clone()
        .unwrap_or_else(|| "experiment".into());
    let any_batch = rows
        .iter()
        .any(|r| !r.experiment.get_untracked().trim().is_empty());
    ImageSamples {
        unit,
        group_factor: Some(group.clone()),
        batch_factor: any_batch.then(|| batch.clone()),
        rows: rows
            .iter()
            .map(|r| {
                let old = saved.rows.iter().find(|o| o.sample == r.sample);
                let mut factors = old.map(|o| o.factors.clone()).unwrap_or_default();
                factors.insert(group.clone(), r.group.get_untracked().trim().to_string());
                let e = r.experiment.get_untracked().trim().to_string();
                if e.is_empty() {
                    factors.remove(&batch);
                } else {
                    factors.insert(batch.clone(), e);
                }
                ImageSample {
                    sample: r.sample.clone(),
                    fields: old.map_or(0, |o| o.fields),
                    usable_fields: old.map_or(0, |o| o.usable_fields),
                    keep: r.keep,
                    factors,
                }
            })
            .collect(),
        checks: Vec::new(),
        table: None,
    }
}

/// A column chooser's choice for a column: unused here, but the roles a
/// table's column can take, in the order the dropdown lists them.
pub const COLUMN_ROLES: [(QpcrColumnRole, &str); 9] = [
    (QpcrColumnRole::Sample, "The sample"),
    (QpcrColumnRole::Group, "The group"),
    (QpcrColumnRole::Experiment, "The experiment"),
    (QpcrColumnRole::Target, "The target"),
    (QpcrColumnRole::Well, "The well"),
    (QpcrColumnRole::Cq, "Cq"),
    (QpcrColumnRole::Role, "What the well holds"),
    (QpcrColumnRole::Quantity, "A standard's amount"),
    (QpcrColumnRole::NotUsed, "Not used"),
];

/// The label of a column's role.
pub fn role_label(role: QpcrColumnRole) -> &'static str {
    COLUMN_ROLES
        .iter()
        .find(|(r, _)| *r == role)
        .map_or("Not used", |(_, l)| l)
}
