//! The ATAC Guide's read assignments and reports, through the project daemon.

use sandhill_proto::{
    AtacAssignment, AtacQuality, AtacReadGroups, AtacReadsSheet, Call, GuidedAnalysis, GuidedKind,
    GuidedStepId, ReadsFound, ReadsRunState, ReadsSelection, ReadsSheet,
};

use super::{Draft, GroupField};
use crate::quick::guided::reads::{banners, words};
use crate::workbench::Workbench;

use super::ATAC_GROUP;

impl Workbench {
    pub(crate) fn is_atac(&self) -> bool {
        self.with_quick_untracked(|q| {
            q.analysis
                .as_ref()
                .is_some_and(|a| a.kind == GuidedKind::BulkAtacseq)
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
                let told = q
                    .card
                    .factors
                    .as_ref()
                    .is_some_and(|f| f.from == sandhill_proto::QuickFrom::Told);
                (!told).then(|| {
                    groups
                        .assignments
                        .iter()
                        .map(|row| (row.sample.clone(), row.group.clone()))
                        .collect::<Vec<_>>()
                })
            })
            .flatten()
            .filter(|pairs| !pairs.is_empty())
        else {
            return;
        };
        let factor = sandhill_proto::QuickFactor::from_pairs(ATAC_GROUP.into(), pairs);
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
        let wb = self.clone();
        self.task(async move {
            let state = state.await.ok();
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
        match draft.assignments() {
            Ok(assignments) => self.atac_save_reads(draft.selection, assignments, false),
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
                    assignments,
                }) => {
                    selection.samples = samples;
                    selection.sample_sheet = Some(path);
                    wb.atac_save_reads(selection, assignments, true);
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
        let save = daemon.call_in_order::<GuidedAnalysis>(Call::SaveAtacReads {
            project: project.clone(),
            selection,
            assignments,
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
}
