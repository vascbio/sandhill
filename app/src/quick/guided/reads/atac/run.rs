//! The ATAC Guide's read assignments and reports, through the project daemon.

use sandhill_proto::{
    AtacAssignment, AtacQuality, AtacReadGroups, AtacReadsSheet, Call, ChipChoice, ChipControlKind,
    ChipSuggestion, ChipTarget, GuidedAnalysis, GuidedKind, GuidedStepId, ReadsFound,
    ReadsRunState, ReadsSelection, ReadsSheet,
};

use super::{ChipDraft, Draft, GroupField};
use crate::quick::guided::reads::{banners, words};
use crate::workbench::Workbench;

use super::ATAC_GROUP;

impl Workbench {
    /// Peaks found on a server through the nf-core runner: Bulk ATAC-seq,
    /// or ChIP-seq, CUT&RUN or CUT&Tag, which share Your reads, Find the
    /// peaks and Read quality's flow.
    pub(crate) fn is_peaks(&self) -> bool {
        self.with_quick_untracked(|q| q.analysis.as_ref().is_some_and(|a| a.kind.peaks()))
            .unwrap_or(false)
    }

    /// ChIP-seq, CUT&RUN or CUT&Tag.
    pub(crate) fn is_chip(&self) -> bool {
        self.with_quick_untracked(|q| {
            q.analysis
                .as_ref()
                .is_some_and(|a| a.kind == GuidedKind::ChipCut)
        })
        .unwrap_or(false)
    }

    /// Your samples' Group factor, from the groups confirmed in Your reads,
    /// in their order: nf-core used them for one track per group, so they
    /// are set there, and Levels… still sets their order (Juanjose,
    /// 2026-12-06, question 792). A card whose factors someone set is kept.
    pub(crate) fn atac_group_factor(&self) {
        let Some(pairs) = self
            .with_quick_untracked(|q| {
                let groups = q.analysis.as_ref()?.reads.as_ref()?.atac.as_ref()?;
                // Controls are in no group: they leave Your samples.
                let told = q
                    .card
                    .factors
                    .as_ref()
                    .is_some_and(|f| f.from == sandhill_proto::QuickFrom::Told);
                (!told).then(|| {
                    groups
                        .assignments
                        .iter()
                        .filter(|row| !row.is_control())
                        .map(|row| (row.sample.clone(), row.group.clone()))
                        .collect::<Vec<_>>()
                })
            })
            .flatten()
            .filter(|pairs| !pairs.is_empty())
        else {
            return;
        };
        let mut factor = sandhill_proto::QuickFactor::from_pairs(ATAC_GROUP.into(), pairs);
        super::reference_first(&mut factor.levels);
        self.update_quick(|q| q.card.factors = Some(sandhill_proto::Known::told(vec![factor])));
        self.quick_save_card();
    }

    pub(crate) fn atac_groups_ready(&self) -> bool {
        self.guide.reads.with_untracked(|guide| {
            !guide.saving
                && guide
                    .atac
                    .draft
                    .as_ref()
                    .is_some_and(|draft| !draft.pending)
        })
    }

    pub(crate) fn atac_open(&self, analysis: &GuidedAnalysis) {
        let (Some(daemon), Some(project), Some(reads)) =
            (self.daemon(), self.project_path(), &analysis.reads)
        else {
            return;
        };
        if let Some(groups) = &reads.atac
            && self
                .guide
                .reads
                .with_untracked(|guide| guide.atac.draft.is_none())
        {
            let draft = self.in_window(|| Draft::new(reads.selection.clone(), (**groups).clone()));
            self.guide
                .reads
                .update(|guide| guide.atac.draft = Some(draft));
        }
        if reads.pipeline.is_none() {
            self.update_quick(|q| {
                if q.step_open.is_none() {
                    q.step_open = Some(GuidedStepId::Reads);
                }
            });
        }
        self.pipeline_open(analysis);
        banners::follow(&crate::welcome::host_label(&self.host), &daemon);
        let selection = reads.selection.clone();
        let scan = words::common_folder(&selection).map(|folder| {
            daemon.call::<ReadsFound>(Call::FindReads {
                folder,
                single_cell: false,
            })
        });
        let state = daemon.call::<ReadsRunState>(Call::ReadsState {
            project: project.clone(),
        });
        let sheet = selection
            .sample_sheet
            .clone()
            .map(|path| daemon.call::<AtacReadsSheet>(Call::ReadAtacSheet { path }));
        // ChIP-seq: the guesses again, for the unticked samples' rows and
        // reasons, the antibodies found and the reads' lengths.
        let chip = (analysis.kind == GuidedKind::ChipCut).then(|| {
            let choice = reads.atac.as_ref().and_then(|groups| groups.chip.clone());
            daemon.call::<ChipSuggestion>(Call::SuggestChipReads {
                samples: selection.samples.clone(),
                sample_sheet: selection.sample_sheet.clone(),
                method: choice.as_ref().map(|c| c.method).unwrap_or_default(),
                antibody: choice.map(|c| c.antibody).filter(|a| !a.is_empty()),
            })
        });
        let wb = self.clone();
        self.task(async move {
            let state = state.await.ok();
            let chip = match chip {
                Some(chip) => chip.await.ok(),
                None => None,
            };
            let found = match scan {
                Some(scan) => Some(scan.await.map_err(|err| format!("{err:#}"))),
                None => None,
            };
            let sheet = match sheet {
                Some(sheet) => sheet.await.ok(),
                None => None,
            };
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            if let Some(suggestion) = &chip {
                wb.in_window(|| {
                    wb.guide.reads.update(|guide| {
                        if let Some(draft) = &mut guide.atac.draft {
                            draft.add_suggestion(suggestion);
                        }
                    });
                });
            }
            wb.guide.reads.update(|guide| {
                guide.state = state;
                guide.found = found;
                if let Some(draft) = &mut guide.atac.draft
                    && !draft.pending
                    && !draft.edited
                    && draft.selection.sample_sheet == selection.sample_sheet
                    && let Some(AtacReadsSheet {
                        sheet: ReadsSheet::NfCore { samples },
                        assignments,
                    }) = sheet
                {
                    draft.from_sheet = draft.selection.samples == samples
                        && draft.assignments().is_ok_and(|rows| rows == assignments);
                }
            });
        });
    }

    pub(crate) fn atac_read_quality(&self) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let quality = daemon.call::<Option<AtacQuality>>(Call::AtacQuality {
            project: project.clone(),
        });
        let wb = self.clone();
        self.task(async move {
            let result = quality.await;
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            wb.guide.reads.update(|guide| match result {
                Ok(quality) => {
                    guide.atac.quality = quality;
                    guide.atac.quality_error = None;
                }
                Err(error) => guide.atac.quality_error = Some(format!("{error:#}")),
            });
        });
    }

    pub(crate) fn atac_edit_reads(&self, edit: impl FnOnce(&mut ReadsSelection)) {
        let Some(mut draft) = self.guide.reads.with_untracked(|guide| {
            (!guide.pipeline.started() && !guide.pipeline.sending && !guide.saving)
                .then(|| guide.atac.draft.clone())
                .flatten()
        }) else {
            return;
        };
        let before = draft.selection.clone();
        edit(&mut draft.selection);
        if before != draft.selection {
            let groups = &mut draft.groups;
            self.in_window(|| {
                for (old, new) in before.samples.iter().zip(&draft.selection.samples) {
                    if let Some(group) = groups.iter_mut().find(|group| group.sample == old.name) {
                        group.sample.clone_from(&new.name);
                    } else if new.included {
                        groups.push(GroupField::new(AtacAssignment {
                            sample: new.name.clone(),
                            group: new.name.clone(),
                            replicate: 1,
                            ..AtacAssignment::default()
                        }));
                    }
                }
            });
            draft.pending = true;
            draft.edited = true;
            draft.from_sheet = false;
        }
        self.guide.reads.update(|guide| {
            guide.atac.draft = Some(draft);
            guide.saving = false;
            guide.renaming = None;
            guide.save_error = None;
        });
    }

    pub(crate) fn atac_group_edited(&self) {
        self.guide.reads.update(|guide| {
            if let Some(draft) = &mut guide.atac.draft {
                draft.pending = true;
                draft.edited = true;
                draft.from_sheet = false;
                guide.save_error = None;
            }
        });
    }

    pub(crate) fn atac_confirm(&self) {
        let Some(draft) = self.guide.reads.with_untracked(|r| r.atac.draft.clone()) else {
            return;
        };
        let chip = draft.chip.as_ref().map(|chip| chip.choice.clone());
        match draft.assignments() {
            Ok(assignments) => self.atac_save_reads(draft.selection, assignments, false, chip),
            Err(error) => self
                .guide
                .reads
                .update(|guide| guide.save_error = Some(error)),
        }
    }

    pub(crate) fn atac_take_sheet(&self, path: String) {
        let (Some(daemon), Some(project), Some(mut selection)) =
            (self.daemon(), self.project_path(), self.reads_selection())
        else {
            return;
        };
        if self.guide.reads.with_untracked(|guide| {
            guide.saving || guide.pipeline.started() || guide.pipeline.sending
        }) {
            return;
        }
        self.guide.reads.update(|guide| {
            guide.saving = true;
            guide.save_error = None;
        });
        let read = daemon.call::<AtacReadsSheet>(Call::ReadAtacSheet { path: path.clone() });
        let chip = self
            .guide
            .reads
            .with_untracked(|guide| {
                guide
                    .atac
                    .draft
                    .as_ref()?
                    .chip
                    .as_ref()
                    .map(|c| c.choice.clone())
            })
            .or_else(|| self.is_chip().then(ChipChoice::default));
        let wb = self.clone();
        self.task(async move {
            let result = read.await;
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            wb.guide.reads.update(|guide| guide.saving = false);
            match result {
                Ok(AtacReadsSheet {
                    sheet: ReadsSheet::NfCore { samples },
                    ..
                }) if chip.is_some() => {
                    selection.samples = samples;
                    selection.sample_sheet = Some(path);
                    wb.chip_suggest(selection, chip.clone().unwrap_or_default(), true);
                }
                Ok(AtacReadsSheet {
                    sheet: ReadsSheet::NfCore { samples },
                    assignments,
                }) => {
                    selection.samples = samples;
                    selection.sample_sheet = Some(path);
                    wb.atac_save_reads(selection, assignments, true, None);
                }
                Ok(AtacReadsSheet {
                    sheet: ReadsSheet::Conditions { .. },
                    ..
                }) if chip.is_some() => {
                    selection.sample_sheet = Some(path);
                    wb.chip_suggest(selection, chip.clone().unwrap_or_default(), false);
                }
                Ok(AtacReadsSheet {
                    sheet: ReadsSheet::Conditions { .. },
                    ..
                }) => {
                    wb.guide.reads.update(|guide| guide.saving = true);
                    let groups = daemon
                        .call::<Vec<AtacAssignment>>(Call::SuggestAtacGroups {
                            samples: selection.samples.clone(),
                            sample_sheet: Some(path.clone()),
                        })
                        .await;
                    if wb.project_path().as_deref() != Some(&project) {
                        return;
                    }
                    let draft = groups.map(|assignments| {
                        selection.sample_sheet = Some(path);
                        wb.in_window(|| {
                            Draft::new(
                                selection,
                                AtacReadGroups {
                                    assignments,
                                    needs_confirmation: true,
                                    chip: None,
                                },
                            )
                        })
                    });
                    wb.guide.reads.update(|guide| {
                        guide.saving = false;
                        match draft {
                            Ok(draft) => guide.atac.draft = Some(draft),
                            Err(err) => guide.save_error = Some(format!("{err:#}")),
                        }
                    });
                }
                Err(err) => wb
                    .guide
                    .reads
                    .update(|guide| guide.save_error = Some(format!("{err:#}"))),
            }
        });
    }

    fn atac_save_reads(
        &self,
        selection: ReadsSelection,
        assignments: Vec<AtacAssignment>,
        from_sheet: bool,
        chip: Option<ChipChoice>,
    ) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        if self.guide.reads.with_untracked(|guide| {
            guide.saving || guide.pipeline.started() || guide.pipeline.sending
        }) {
            return;
        }
        self.guide.reads.update(|guide| {
            guide.saving = true;
            guide.save_error = None;
        });
        let unticked = self.guide.reads.with_untracked(|guide| {
            guide
                .atac
                .draft
                .as_ref()
                .and_then(|draft| draft.chip.clone())
        });
        let save = daemon.call_in_order::<GuidedAnalysis>(Call::SaveAtacReads {
            project: project.clone(),
            selection,
            assignments,
            chip,
        });
        let wb = self.clone();
        self.task(async move {
            let result = save.await;
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            match result {
                Ok(analysis) => {
                    let draft = analysis.reads.as_ref().and_then(|reads| {
                        let groups = reads.atac.as_ref()?;
                        let mut draft = wb
                            .in_window(|| Draft::new(reads.selection.clone(), (**groups).clone()));
                        draft.from_sheet = from_sheet;
                        // Keep the guesses' reasons and the unticked rows.
                        if let (Some(chip), Some(before)) = (&mut draft.chip, &unticked) {
                            chip.antibodies.clone_from(&before.antibodies);
                            chip.unticked.clone_from(&before.unticked);
                            chip.read_lengths.clone_from(&before.read_lengths);
                        }
                        Some(draft)
                    });
                    wb.guide.reads.update(|guide| {
                        guide.saving = false;
                        guide.atac.draft = draft;
                        guide.pipeline.plan = None;
                        guide.pipeline.plan_error = None;
                        guide.pipeline.reviewing = false;
                    });
                    wb.sc_load_record(Ok(analysis));
                    wb.guided_check_links();
                }
                Err(err) => wb.guide.reads.update(|guide| {
                    guide.saving = false;
                    guide.save_error = Some(format!("{err:#}"));
                }),
            }
        });
    }

    /// ChIP-seq's guesses for this selection, as a fresh draft: the antibody
    /// asked for, what it is against guessed again, and the samples
    /// unticked with their reasons. A full nf-core sheet is saved as written.
    pub(crate) fn chip_suggest(&self, selection: ReadsSelection, choice: ChipChoice, save: bool) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        self.guide.reads.update(|guide| {
            guide.saving = true;
            guide.save_error = None;
        });
        let antibody = (!choice.antibody.is_empty()).then(|| choice.antibody.clone());
        let suggest = daemon.call::<ChipSuggestion>(Call::SuggestChipReads {
            samples: selection.samples.clone(),
            sample_sheet: selection.sample_sheet.clone(),
            method: choice.method,
            antibody,
        });
        let wb = self.clone();
        self.task(async move {
            let result = suggest.await;
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            let suggestion = match result {
                Ok(suggestion) => suggestion,
                Err(err) => {
                    wb.guide.reads.update(|guide| {
                        guide.saving = false;
                        guide.save_error = Some(format!("{err:#}"));
                    });
                    return;
                }
            };
            let mut selection = selection;
            for sample in &mut selection.samples {
                sample.included = !suggestion
                    .unticked
                    .iter()
                    .any(|(name, _)| *name == sample.name);
            }
            let mut draft = wb.in_window(|| {
                Draft::new(
                    selection.clone(),
                    AtacReadGroups {
                        assignments: suggestion.assignments.clone(),
                        needs_confirmation: true,
                        chip: None,
                    },
                )
            });
            draft.chip = Some(ChipDraft::from_suggestion(&suggestion, None));
            draft.edited = true;
            wb.guide.reads.update(|guide| {
                guide.saving = false;
                guide.atac.draft = Some(draft.clone());
            });
            if save && let Ok(assignments) = draft.assignments() {
                wb.atac_save_reads(selection, assignments, true, Some(suggestion.choice));
            }
        });
    }

    /// The `_1` and `_2` files whose ends differ read as two samples each,
    /// guessed again (Q1109).
    pub(crate) fn chip_read_as_two(&self) {
        let Some((selection, choice, split)) = self.guide.reads.with_untracked(|guide| {
            let draft = guide.atac.draft.as_ref()?;
            let chip = draft.chip.as_ref()?;
            let split: Vec<String> = chip.ends_differ.iter().map(|(n, _)| n.clone()).collect();
            Some((draft.selection.clone(), chip.choice.clone(), split))
        }) else {
            return;
        };
        if split.is_empty() {
            return;
        }
        self.chip_suggest(super::read_as_two(&selection, &split), choice, false);
    }

    /// Bulk ATAC-seq's Read As Two Samples: the split samples' groups and
    /// replicates guessed again, to confirm (Q1172).
    pub(crate) fn atac_read_as_two(&self, split: &[String]) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let Some(selection) = self
            .guide
            .reads
            .with_untracked(|r| r.atac.draft.as_ref().map(|d| d.selection.clone()))
        else {
            return;
        };
        let selection = super::read_as_two(&selection, split);
        self.guide.reads.update(|guide| {
            guide.saving = true;
            guide.save_error = None;
            guide.ends_differ.clear();
        });
        let groups = daemon.call::<Vec<AtacAssignment>>(Call::SuggestAtacGroups {
            samples: selection.samples.clone(),
            sample_sheet: None,
        });
        let wb = self.clone();
        self.task(async move {
            let groups = groups.await;
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            let draft = groups.map(|assignments| {
                wb.in_window(|| {
                    let mut draft = Draft::new(
                        selection,
                        AtacReadGroups {
                            assignments,
                            needs_confirmation: true,
                            chip: None,
                        },
                    );
                    draft.edited = true;
                    draft
                })
            });
            wb.guide.reads.update(|guide| {
                guide.saving = false;
                match draft {
                    Ok(draft) => guide.atac.draft = Some(draft),
                    Err(err) => guide.save_error = Some(format!("{err:#}")),
                }
            });
        });
    }

    /// "This analysis is about": another antibody's samples ticked, the
    /// rest unticked, guessed again.
    pub(crate) fn chip_about(&self, antibody: String) {
        let Some((selection, mut choice)) = self.guide.reads.with_untracked(|guide| {
            let draft = guide.atac.draft.as_ref()?;
            Some((draft.selection.clone(), draft.chip.as_ref()?.choice.clone()))
        }) else {
            return;
        };
        if choice.antibody.eq_ignore_ascii_case(&antibody) {
            return;
        }
        choice.antibody = antibody;
        let mut selection = selection;
        for sample in &mut selection.samples {
            sample.included = true;
        }
        self.chip_suggest(selection, choice, false);
    }

    /// What the antibody is against, picked: it sets sharp or wide peaks.
    pub(crate) fn chip_target(&self, target: ChipTarget) {
        self.guide.reads.update(|guide| {
            if let Some(draft) = &mut guide.atac.draft
                && let Some(chip) = &mut draft.chip
                && chip.choice.target != target
            {
                chip.choice.target = target;
                chip.target_guessed = false;
                draft.pending = true;
                draft.edited = true;
                draft.from_sheet = false;
                guide.save_error = None;
            }
        });
    }

    /// The spike-in, picked (CUT&RUN and CUT&Tag, Q976).
    pub(crate) fn chip_spike_in(&self, spike: sandhill_proto::ChipSpikeIn) {
        self.guide.reads.update(|guide| {
            if let Some(draft) = &mut guide.atac.draft
                && let Some(chip) = &mut draft.chip
                && chip.choice.spike_in != spike
            {
                chip.choice.spike_in = spike;
                draft.pending = true;
                draft.edited = true;
                draft.from_sheet = false;
                guide.save_error = None;
            }
        });
    }

    /// A file made a control of this kind, or a sample again (`None`).
    pub(crate) fn chip_control_kind(&self, sample: String, kind: Option<ChipControlKind>) {
        self.guide.reads.update(|guide| {
            if let Some(draft) = &mut guide.atac.draft {
                if let Some(field) = draft.groups.iter().find(|field| field.sample == sample) {
                    field.control_kind.set(kind);
                    if kind.is_some() {
                        field.control.set(String::new());
                    }
                }
                draft.pending = true;
                draft.edited = true;
                draft.from_sheet = false;
                guide.save_error = None;
            }
        });
    }

    /// A sample's control, picked from the controls.
    pub(crate) fn chip_control(&self, sample: String, control: String) {
        self.guide.reads.update(|guide| {
            if let Some(draft) = &mut guide.atac.draft {
                if let Some(field) = draft.groups.iter().find(|field| field.sample == sample) {
                    field.control.set(control);
                }
                draft.pending = true;
                draft.edited = true;
                draft.from_sheet = false;
                guide.save_error = None;
            }
        });
    }
}
