//! Experiment design, the Bulk RNA-seq Guide's first step (Juanjose,
//! 2026-12-07, `docs/design/done/experiment-design-plan.md`; drawn in
//! `docs/design/ui/experiment-design/experiment-design-page.html`): the
//! questions on one page with the suggestions below (Q841), Work It Out
//! (Q842), Make the Sheet (Q843), and the skipped step of an analysis made
//! from data with its Fill In (Q844). The daemon works out the suggestions
//! from its rules; this module only keeps the answers being typed and
//! draws what the daemon returns.

pub mod bench;
pub mod chip;
pub mod view;

use sandhill_proto::{
    Call, DESIGN_SHEET_TEXT, DesignAdvice, DesignAnswers, DesignGroup, DesignRna, DesignSheet,
    DesignStart, GuidedAnalysis, GuidedDesign, GuidedStepId,
};

use crate::workbench::Workbench;

/// The rail's line before it is answered.
pub const PURPOSE: &str = "before sequencing: samples, library and reads";
/// Western blot's and RT-qPCR's, as drawn (phase 5).
pub const PURPOSE_BLOTS: &str = "before the experiment: samples, gel and loading";
pub const PURPOSE_QPCR: &str = "before the experiment: genes, plates and wells";

/// The step's rail line before it is answered, for the analysis's kind.
pub fn purpose(analysis: &GuidedAnalysis) -> &'static str {
    match analysis.kind {
        sandhill_proto::GuidedKind::WesternBlot => PURPOSE_BLOTS,
        sandhill_proto::GuidedKind::Rtqpcr => PURPOSE_QPCR,
        _ => PURPOSE,
    }
}
/// What the page says first.
pub const EXPLANATION: &str = "Answer a few questions about your samples and what you want to find. Sandhill suggests how to prepare them and what to ask the sequencing facility for, with the reason and the source of each suggestion. Your facility’s advice comes first.";
/// Bulk ATAC-seq's first line, as drawn.
pub const EXPLANATION_ATAC: &str = "Answer a few questions about your cells and what you want to find. Sandhill suggests how to prepare them and what to ask the sequencing facility for, with the reason and the source of each suggestion. Your facility’s advice comes first.";
/// Your reads' line in a plan with no reads yet.
pub const WAITING: &str = "waiting for the reads from the facility";
/// The faint steps' tooltip in a small RNA plan.
pub const SMALL_RNA_LATER: &str = "Small RNA analysis isn’t in Sandhill yet.";

/// The step's state while the page is open: the answers as typed, saved
/// as they change, and the daemon's suggestions for them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DesignGuide {
    /// The project these answers belong to.
    pub project: Option<String>,
    pub answers: Option<DesignAnswers>,
    pub advice: Option<DesignAdvice>,
    /// A save is on its way; `dirty`: the answers changed since it left.
    pub saving: bool,
    pub dirty: bool,
    /// Make the Sheet is running.
    pub making: bool,
    /// The sheet just made (also in the record).
    pub made: Option<DesignSheet>,
    /// Work It Out's panel is open.
    pub work_it_out: bool,
    /// Organism's Other… row is open.
    pub other_organism: bool,
    /// The group being renamed, and the group asked "Remove …?".
    pub renaming: Option<usize>,
    pub removing: Option<usize>,
    pub error: Option<String>,
    /// A plan's Your reads: the device chosen in Count on: (none: the
    /// first offered), the folder chosen there, what was found there, and
    /// whether they are being used.
    pub reads_host: Option<String>,
    pub reads_folder: Option<String>,
    pub looking: bool,
    pub found: Option<Result<sandhill_proto::ReadsFound, String>>,
    pub attaching: bool,
    pub reads_error: Option<String>,
    /// Continue on…: its Name and place is open, the folder it goes in on
    /// the reads' device.
    pub continuing: bool,
    pub continue_parent: Option<String>,
    /// RT-qPCR's plate layout: the plate shown.
    pub plate: usize,
    /// ChIP-seq's written request, as the facility reads it (`design-sheet`).
    pub request: Option<String>,
}

/// The devices Count on: offers for a plan's reads: This Mac first, then
/// the connected servers; for ATAC-seq, ChIP-seq, CUT&RUN and CUT&Tag the
/// servers only, since their peaks are found only on a server ("Find the
/// peaks on:").
pub fn reads_hosts(analysis: &GuidedAnalysis, own: &str) -> Vec<String> {
    let devices = crate::devices::devices();
    devices
        .hosts()
        .into_iter()
        .filter(|h| h == own || devices.daemon(h).is_some())
        .filter(|h| !(is_atac(analysis) && h == sandhill_link::LOCAL))
        .collect()
}

/// The device the reads are looked for on: the one chosen, else the
/// plan's own, else (an ATAC-seq plan kept on This Mac) the first server.
pub fn reads_host(d: &DesignGuide, analysis: &GuidedAnalysis, own: &str) -> Option<String> {
    let hosts = reads_hosts(analysis, own);
    d.reads_host
        .clone()
        .filter(|h| hosts.contains(h))
        .or_else(|| hosts.iter().find(|h| *h == own).cloned())
        .or_else(|| hosts.first().cloned())
}

fn is_atac(analysis: &GuidedAnalysis) -> bool {
    analysis.kind.peaks()
}

pub fn design(analysis: &GuidedAnalysis) -> Option<&GuidedDesign> {
    analysis
        .has_design()
        .then_some(analysis.design.as_deref())
        .flatten()
}

/// The skipped step's rail line: an analysis made from data, not filled in.
pub fn skipped(analysis: &GuidedAnalysis, id: GuidedStepId) -> Option<&'static str> {
    (id == GuidedStepId::Design && design(analysis).is_some_and(GuidedDesign::skipped)).then_some(
        match analysis.kind {
            sandhill_proto::GuidedKind::WesternBlot => "Skipped: started from the pictures",
            sandhill_proto::GuidedKind::Rtqpcr => "Skipped: started from the export",
            _ if analysis.reads.is_some() => "Skipped: started from the reads",
            _ => "Skipped: started from a count table",
        },
    )
}

/// The Guide opens past the step in an analysis made from data, filled in
/// or not; a press still opens it.
pub fn passed_over(analysis: &GuidedAnalysis, id: GuidedStepId) -> bool {
    id == GuidedStepId::Design
        && design(analysis).is_some_and(|design| design.start == DesignStart::FromData)
}

/// A plan of small RNA: the steps after Your reads stay faint (section 7).
pub fn small_rna_plan(analysis: &GuidedAnalysis) -> bool {
    analysis.waits_for_reads()
        && design(analysis)
            .and_then(|design| design.answers.as_ref())
            .is_some_and(|answers| answers.rna == Some(DesignRna::Small))
}

/// The page's line for the skipped step.
pub fn skipped_page(analysis: &GuidedAnalysis) -> &'static str {
    if analysis.kind == sandhill_proto::GuidedKind::WesternBlot {
        "You started from the pictures, so this step was skipped. Fill it in to add the plan to the report."
    } else if analysis.kind == sandhill_proto::GuidedKind::Rtqpcr {
        "You started from the export, so this step was skipped. Fill it in to add the plan to the report."
    } else if analysis.reads.is_some() {
        "You started from the reads, so this step was skipped. Fill it in to have Sandhill check the reads against your plan and add the plan to the report."
    } else {
        "You started from a count table, so this step was skipped. Fill it in to add the plan to the report."
    }
}

/// The sheet to open: the PDF when there is one, else the text.
pub fn sheet_file(sheet: &DesignSheet) -> &str {
    sheet.pdf.as_deref().unwrap_or(DESIGN_SHEET_TEXT)
}

impl Workbench {
    /// Keeps the page's answers with the open project's record: read once
    /// per project, with the suggestions the rules give them now.
    pub fn design_sync(&self, analysis: &GuidedAnalysis) {
        let project = self.project_path();
        if self
            .guide
            .design
            .with_untracked(|d| d.project == project && (d.answers.is_some() || d.saving))
        {
            return;
        }
        let answers = design(analysis).and_then(|d| d.answers.clone());
        let made = design(analysis).and_then(|d| d.sheet.clone());
        let fresh = DesignGuide {
            project: project.clone(),
            answers: answers.clone(),
            made,
            ..DesignGuide::default()
        };
        if self.guide.design.with_untracked(|d| *d == fresh) {
            return;
        }
        // A bench plan's typed answers, as saved.
        let typed = answers.as_ref();
        let joined = |list: Option<&Vec<String>>| list.map(|l| l.join(", ")).unwrap_or_default();
        self.guide.design_protein.set(
            typed
                .and_then(|a| a.blot.as_ref())
                .map(|b| b.protein.clone())
                .unwrap_or_default(),
        );
        self.guide.design_genes.set(joined(
            typed.and_then(|a| a.qpcr.as_ref()).map(|q| &q.genes),
        ));
        self.guide.design_references.set(joined(
            typed.and_then(|a| a.qpcr.as_ref()).map(|q| &q.references),
        ));
        self.guide.design_antibody.set(
            typed
                .and_then(|a| a.chip.as_ref())
                .map(|c| c.antibody.clone())
                .unwrap_or_default(),
        );
        // A ChIP plan's sheet, once written: the request shown under it.
        if fresh.made.is_some() && typed.is_some_and(DesignAnswers::chip_cut) {
            self.design_read_request();
        }
        self.guide.design.set(fresh);
        let (Some(answers), Some(daemon)) = (answers, self.daemon()) else {
            return;
        };
        let wb = self.clone();
        self.task(async move {
            let advice = daemon
                .call::<DesignAdvice>(Call::GuidedDesignAdvice { answers })
                .await;
            wb.guide.design.update(|d| {
                if d.project != project {
                    return;
                }
                match advice {
                    Ok(advice) => d.advice = Some(advice),
                    Err(err) => d.error = Some(format!("{err:#}")),
                }
            });
        });
    }

    /// An answer changed: kept at once, saved, and the suggestions asked
    /// for again.
    pub fn design_change(&self, change: impl FnOnce(&mut DesignAnswers)) {
        let mut started = false;
        let kind = self
            .guided_analysis()
            .map_or(sandhill_proto::GuidedKind::BulkRnaseq, |a| a.kind);
        self.guide.design.update(|d| {
            let answers = d
                .answers
                .get_or_insert_with(|| DesignAnswers::first_for(kind));
            change(answers);
            if d.saving {
                d.dirty = true;
            } else {
                d.saving = true;
                started = true;
            }
        });
        if started {
            self.design_save();
        }
    }

    /// Fill In: the skipped step's first answers.
    pub fn design_fill_in(&self) {
        self.design_change(|_| {});
    }

    /// Saves the answers as they are, again while they changed meanwhile,
    /// then reads the record back (the step's status may have changed).
    fn design_save(&self) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            self.guide.design.update(|d| d.saving = false);
            return;
        };
        let wb = self.clone();
        self.task(async move {
            while let Some(answers) = wb.guide.design.with_untracked(|d| {
                (d.project.as_deref() == Some(project.as_str()))
                    .then(|| d.answers.clone())
                    .flatten()
            }) {
                wb.guide.design.update(|d| d.dirty = false);
                let saved = daemon
                    .call::<DesignAdvice>(Call::GuidedDesignSave {
                        project: project.clone(),
                        answers,
                    })
                    .await;
                let again = wb.guide.design.with_untracked(|d| d.dirty);
                wb.guide.design.update(|d| match saved {
                    Ok(advice) => {
                        d.advice = Some(advice);
                        d.error = None;
                    }
                    Err(err) => d.error = Some(format!("{err:#}")),
                });
                if !again {
                    break;
                }
            }
            wb.guide.design.update(|d| d.saving = false);
            wb.design_reread(&daemon, &project).await;
        });
    }

    /// The record read back, then `step` opened (a plan's data came).
    pub(super) async fn design_reread_open(
        &self,
        daemon: &crate::daemon::Daemon,
        project: &str,
        step: GuidedStepId,
    ) {
        self.design_reread(daemon, project).await;
        if self.project_path().as_deref() == Some(project) {
            self.update_quick(|q| q.step_open = Some(step));
        }
    }

    async fn design_reread(&self, daemon: &crate::daemon::Daemon, project: &str) {
        let read = daemon
            .call::<GuidedAnalysis>(Call::GuidedRead {
                project: project.to_owned(),
            })
            .await;
        if self.project_path().as_deref() != Some(project) {
            return;
        }
        if let Ok(mut analysis) = read {
            analysis.add_missing_steps();
            self.update_quick(|q| q.analysis = Some(analysis));
        }
    }

    /// Make the Sheet: the files in `design/`, then the record read back.
    pub fn design_make_sheet(&self) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let ready = self.guide.design.with_untracked(|d| {
            !d.making && !d.saving && d.answers.as_ref().is_some_and(DesignAnswers::sheet_ready)
        });
        if !ready {
            return;
        }
        self.guide.design.update(|d| {
            d.making = true;
            d.error = None;
        });
        // The step stays open, with Open the Sheet and Continue, once the
        // record says it is done.
        self.update_quick(|q| q.step_open = Some(GuidedStepId::Design));
        let wb = self.clone();
        self.task(async move {
            let made = daemon
                .call::<DesignSheet>(Call::GuidedDesignSheet {
                    project: project.clone(),
                })
                .await;
            wb.guide.design.update(|d| {
                d.making = false;
                match made {
                    Ok(sheet) => d.made = Some(sheet),
                    Err(err) => d.error = Some(format!("{err:#}")),
                }
            });
            wb.design_reread(&daemon, &project).await;
            let chip = wb.guide.design.with_untracked(|d| {
                d.made.is_some() && d.answers.as_ref().is_some_and(DesignAnswers::chip_cut)
            });
            if chip {
                wb.design_read_request();
            }
        });
    }

    /// A ChIP plan's request as written, shown under the sheet's files.
    pub fn design_read_request(&self) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let wb = self.clone();
        self.task(async move {
            let read = daemon
                .call::<sandhill_proto::FileText>(Call::ReadFile {
                    path: format!("{project}/{DESIGN_SHEET_TEXT}"),
                })
                .await;
            wb.guide.design.update(|d| {
                if d.project.as_deref() == Some(project.as_str()) {
                    d.request = read.ok().map(|file| file.text);
                }
            });
        });
    }

    /// Open the Sheet: the PDF, else the text, in Sandhill.
    pub fn design_open_sheet(&self) {
        if let Some(sheet) = self.guide.design.with_untracked(|d| d.made.clone()) {
            self.open_file(sheet_file(&sheet).to_owned());
        }
    }

    /// Show in Finder: the design folder's sheet.
    pub fn design_show_in_finder(&self) {
        let (Some(project), Some(sheet)) = (
            self.project_path(),
            self.guide.design.with_untracked(|d| d.made.clone()),
        ) else {
            return;
        };
        crate::panes::files::reveal(self, format!("{project}/{}", sheet_file(&sheet)));
    }

    /// A group renamed: the name typed in its row.
    pub fn design_rename_done(&self) {
        let Some(ix) = self.guide.design.with_untracked(|d| d.renaming) else {
            return;
        };
        let name = self.guide.design_text.get_untracked().trim().to_string();
        self.guide.design.update(|d| d.renaming = None);
        if !name.is_empty() {
            self.design_change(|a| {
                if let Some(group) = a.groups.get_mut(ix) {
                    group.name = name;
                }
            });
        }
    }

    pub fn design_rename(&self, ix: usize) {
        let name = self.guide.design.with_untracked(|d| {
            d.answers
                .as_ref()
                .and_then(|a| a.groups.get(ix))
                .map(|g| g.name.clone())
        });
        if let Some(name) = name {
            self.guide.design_text.set(name);
            self.guide.design.update(|d| {
                d.renaming = Some(ix);
                d.removing = None;
            });
        }
    }

    pub fn design_add_group(&self) {
        self.design_change(|a| {
            let n = a.groups.len() + 1;
            a.groups.push(DesignGroup::new(&format!("Group {n}"), 3));
        });
    }

    pub fn design_remove_group(&self, ix: usize) {
        self.guide.design.update(|d| d.removing = None);
        self.design_change(|a| {
            if a.groups.len() > 1 && ix < a.groups.len() {
                a.groups.remove(ix);
            }
        });
    }

    /// A group's samples, one more or fewer, never under 1.
    pub fn design_group_samples(&self, ix: usize, by: i32) {
        self.design_change(|a| {
            if let Some(group) = a.groups.get_mut(ix) {
                group.samples = group.samples.saturating_add_signed(by).clamp(1, 200);
            }
        });
    }

    /// Batches' − and + (question 860).
    pub fn design_batches_by(&self, by: i32) {
        self.design_change(|a| a.batches = next_batches(a, by));
    }
}

/// Batches after − or +: + starts at 2, − below 2 leaves it not set, and
/// never more than the people (paired) or samples there are to spread.
pub fn next_batches(a: &DesignAnswers, by: i32) -> Option<u32> {
    let most = a.batch_units();
    match a.batches.map(|n| n.min(most)) {
        None if by > 0 && most >= 2 => Some(2),
        None => None,
        Some(n) if by < 0 && n <= 2 => None,
        Some(n) => Some(n.saturating_add_signed(by).clamp(2, most.max(2))),
    }
}

/// Under Batches, once set: how many of each group each batch holds,
/// "Batch 1: Control 2, Treated 1 · Batch 2: Control 1, Treated 2".
pub fn batches_line(a: &DesignAnswers) -> Option<String> {
    let n = a.batch_count()?;
    let numbers = sandhill_proto::design_batches(&a.groups, a.paired, n);
    let batches: Vec<String> = (1..=n)
        .map(|batch| {
            let groups: Vec<String> = a
                .groups
                .iter()
                .zip(&numbers)
                .filter_map(|(group, numbers)| {
                    let count = numbers.iter().filter(|&&b| b == batch).count();
                    (count > 0).then(|| format!("{} {count}", group.name.trim()))
                })
                .collect();
            format!("Batch {batch}: {}", groups.join(", "))
        })
        .collect();
    Some(format!(
        "{}. Each sample’s batch goes in the sheet.",
        batches.join(" · ")
    ))
}

impl Workbench {
    /// Count on: (Find the peaks on: for ATAC-seq): another device; the
    /// folder is chosen again there.
    pub fn design_choose_reads_host(&self, host: String) {
        self.guide.design.update(|d| {
            if d.reads_host.as_deref() != Some(host.as_str()) {
                d.reads_host = Some(host);
                d.reads_folder = None;
                d.found = None;
                d.looking = false;
                d.reads_error = None;
                d.continuing = false;
                d.continue_parent = None;
            }
        });
    }

    /// The device the plan's reads are looked for on, and its daemon.
    fn design_reads_daemon(&self) -> Option<(String, std::rc::Rc<crate::daemon::Daemon>)> {
        let analysis = self.guided_analysis()?;
        let host = self
            .guide
            .design
            .with_untracked(|d| reads_host(d, &analysis, &self.host))?;
        let daemon = if host == self.host {
            self.daemon()?
        } else {
            crate::devices::devices().daemon(&host)?
        };
        Some((host, daemon))
    }

    /// A folder on `host`: this Mac's open panel, or on a server
    /// Sandhill's own chooser.
    fn design_pick_folder_on(
        &self,
        host: &str,
        daemon: std::rc::Rc<crate::daemon::Daemon>,
        mac: &str,
        title: &str,
        chosen: impl Fn(String) + 'static,
    ) {
        if host == sandhill_link::LOCAL {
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
            return;
        }
        let chooser = self.guide.chooser;
        let dialog = crate::welcome::folder_dialog::FolderDialog::new(
            daemon,
            format!("{title} on {}", crate::welcome::host_label(host)),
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

    /// A plan's Your reads: Choose the Folder…, on the device chosen.
    pub fn design_reads_folder(&self) {
        let Some((host, daemon)) = self.design_reads_daemon() else {
            return;
        };
        let wb = self.clone();
        self.design_pick_folder_on(
            &host,
            daemon,
            "Choose",
            "Choose the Reads Folder",
            move |path| wb.design_find_reads(path),
        );
    }

    /// Looks in `folder` for FASTQ files, on the device chosen.
    pub fn design_find_reads(&self, folder: String) {
        let Some((_, daemon)) = self.design_reads_daemon() else {
            return;
        };
        self.guide.design.update(|d| {
            d.reads_folder = Some(folder.clone());
            d.looking = true;
            d.found = None;
            d.reads_error = None;
        });
        let wb = self.clone();
        self.task(async move {
            let found = daemon
                .call::<sandhill_proto::ReadsFound>(Call::FindReads {
                    folder: folder.clone(),
                    single_cell: false,
                })
                .await;
            wb.guide.design.update(|d| {
                if d.reads_folder.as_deref() == Some(folder.as_str()) {
                    d.looking = false;
                    d.found = Some(found.map_err(|err| format!("{err:#}")));
                }
            });
        });
    }

    /// The reads found, as the plan's selection: its organism, and its
    /// samples list as the sample sheet when `sheet` is given.
    fn design_selection(
        analysis: &GuidedAnalysis,
        found: sandhill_proto::ReadsFound,
        sheet: Option<String>,
    ) -> sandhill_proto::ReadsSelection {
        let organism = design(analysis)
            .and_then(|d| d.answers.as_ref())
            .and_then(|a| a.organism)
            .unwrap_or(sandhill_proto::DesignOrganism::Human);
        let (picked, species) = organism.reads();
        // Own files are chosen in Your reads once the reads are in.
        let (picked, reference) = match species {
            Some(species) => (
                picked,
                Some(sandhill_proto::ReadsReferenceInput::Ensembl {
                    species: species.into(),
                }),
            ),
            None if picked == sandhill_proto::ReadsOrganism::Other => {
                (sandhill_proto::ReadsOrganism::Human, None)
            }
            None => (picked, None),
        };
        sandhill_proto::ReadsSelection {
            organism: picked,
            samples: found.samples,
            sample_sheet: sheet,
            reference,
        }
    }

    /// Use These Reads: on the plan's own device, linked to the plan with
    /// its samples list as the sample sheet and its organism, then today's
    /// Your reads. On another device, Continue on… asks its name and place.
    pub fn design_use_reads(&self) {
        let (Some(daemon), Some(project), Some(analysis)) =
            (self.daemon(), self.project_path(), self.guided_analysis())
        else {
            return;
        };
        let Some(Ok(found)) = self.guide.design.with_untracked(|d| d.found.clone()) else {
            return;
        };
        let host = self
            .guide
            .design
            .with_untracked(|d| reads_host(d, &analysis, &self.host));
        if host.as_deref() != Some(self.host.as_str()) {
            self.design_continue_ask(&analysis);
            return;
        }
        let sheet = design(&analysis)
            .and_then(|d| d.sheet.as_ref())
            .map(|_| format!("{project}/{}", sandhill_proto::DESIGN_SAMPLES));
        let selection = Self::design_selection(&analysis, found, sheet);
        self.guide.design.update(|d| {
            d.attaching = true;
            d.reads_error = None;
        });
        let wb = self.clone();
        self.task(async move {
            let used = daemon
                .call::<GuidedAnalysis>(Call::GuidedPlanReads {
                    project: project.clone(),
                    selection,
                })
                .await;
            wb.guide.design.update(|d| d.attaching = false);
            match used {
                Ok(_) if wb.project_path().as_deref() == Some(project.as_str()) => {
                    wb.update_quick(|q| q.step_open = Some(GuidedStepId::Reads));
                    // The reads' Guide and R start as for an analysis of reads.
                    wb.quick_start();
                }
                Ok(_) => {}
                Err(err) => wb
                    .guide
                    .design
                    .update(|d| d.reads_error = Some(format!("{err:#}"))),
            }
        });
    }

    /// Continue on…: its Name and place, the plan's name first; on this
    /// Mac the folder starts as ~/Documents, on a server it is chosen.
    fn design_continue_ask(&self, analysis: &GuidedAnalysis) {
        let host = self
            .guide
            .design
            .with_untracked(|d| reads_host(d, analysis, &self.host));
        let parent = (host.as_deref() == Some(sandhill_link::LOCAL))
            .then(|| crate::settings::home().map(|home| home.join("Documents")))
            .flatten()
            .filter(|folder| folder.is_dir())
            .map(|folder| folder.to_string_lossy().into_owned());
        self.guide.design_name.set(analysis.name.clone());
        self.guide.design.update(|d| {
            d.continuing = true;
            d.continue_parent = parent;
            d.reads_error = None;
        });
    }

    /// Continue on…'s Change…: the folder the analysis goes in, there.
    pub fn design_continue_parent(&self) {
        let Some((host, daemon)) = self.design_reads_daemon() else {
            return;
        };
        let wb = self.clone();
        self.design_pick_folder_on(
            &host,
            daemon,
            "Choose",
            "Choose Where It Goes",
            move |path| wb.guide.design.update(|d| d.continue_parent = Some(path)),
        );
    }

    /// Continue on…'s Create: the plan's design/ files read here, the
    /// analysis made there with the plan and the reads, the plan told
    /// where it went, and the new analysis opened.
    pub fn design_continue(&self) {
        let (Some(daemon), Some(project), Some(analysis)) =
            (self.daemon(), self.project_path(), self.guided_analysis())
        else {
            return;
        };
        let Some((host, there)) = self.design_reads_daemon() else {
            return;
        };
        let (found, parent, busy) = self
            .guide
            .design
            .with_untracked(|d| (d.found.clone(), d.continue_parent.clone(), d.attaching));
        let (Some(Ok(found)), Some(parent)) = (found, parent) else {
            return;
        };
        let name = self.guide.design_name.get_untracked().trim().to_string();
        if busy {
            return;
        }
        if name.is_empty() {
            self.guide.design.update(|d| {
                d.reads_error = Some("Give the analysis a name: it is the folder’s too.".into())
            });
            return;
        }
        let Some(plan) = analysis.design.clone() else {
            return;
        };
        let step = analysis
            .steps
            .iter()
            .find(|step| step.id == GuidedStepId::Design)
            .cloned();
        let files: Vec<String> = plan
            .sheet
            .iter()
            .flat_map(|sheet| sheet.files.iter().chain(&sheet.pdf).cloned())
            .collect();
        let kind = analysis.kind;
        let selection = Self::design_selection(&analysis, found, None);
        self.guide.design.update(|d| {
            d.attaching = true;
            d.reads_error = None;
        });
        let wb = self.clone();
        self.task(async move {
            let made = async {
                let mut copied = Vec::new();
                for file in files {
                    copied.push(sandhill_proto::DesignFile {
                        base64: read_base64(&daemon, &format!("{project}/{file}")).await?,
                        path: file,
                    });
                }
                let path = there
                    .call::<String>(Call::GuidedContinuePlan {
                        kind,
                        parent,
                        name,
                        design: plan,
                        step,
                        files: copied,
                        selection,
                    })
                    .await?;
                let noted = daemon
                    .call::<GuidedAnalysis>(Call::GuidedDesignContinued {
                        project: project.clone(),
                        continued: sandhill_proto::DesignContinued {
                            host: host.clone(),
                            path: path.clone(),
                        },
                    })
                    .await?;
                anyhow::Ok((path, noted))
            }
            .await;
            wb.guide.design.update(|d| d.attaching = false);
            match made {
                Ok((path, mut noted)) => {
                    wb.guide.design.update(|d| d.continuing = false);
                    if wb.project_path().as_deref() == Some(project.as_str()) {
                        noted.add_missing_steps();
                        wb.update_quick(|q| q.analysis = Some(noted));
                    }
                    crate::shell::open_project(&host, &path);
                }
                Err(err) => wb
                    .guide
                    .design
                    .update(|d| d.reads_error = Some(format!("{err:#}"))),
            }
        });
    }

    /// Open It: the analysis the plan continued as, on its device.
    pub fn design_open_continued(&self) {
        if let Some(continued) = self
            .guided_analysis()
            .and_then(|a| a.design.and_then(|d| d.continued))
        {
            crate::shell::open_project(&continued.host, &continued.path);
        }
    }

    /// Use a Count Table Instead…: this Mac's file window, then the
    /// count-table steps, keeping the plan.
    pub fn design_use_counts(&self) {
        let picked = crate::checks::pick_paths(
            nsh_core::file_dialog::OpenDialog::files().button_label("Use This Table"),
        );
        let wb = self.clone();
        self.task(async move {
            if let Ok(Some(paths)) = picked.await
                && let Some(path) = paths.into_iter().next()
            {
                wb.design_use_counts_at(path.to_string_lossy().into_owned());
            }
        });
    }

    pub fn design_use_counts_at(&self, counts: String) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        self.guide.design.update(|d| {
            d.attaching = true;
            d.reads_error = None;
        });
        let wb = self.clone();
        self.task(async move {
            let used = daemon
                .call::<GuidedAnalysis>(Call::GuidedPlanCounts {
                    project: project.clone(),
                    counts,
                })
                .await;
            wb.guide.design.update(|d| d.attaching = false);
            match used {
                Ok(_) if wb.project_path().as_deref() == Some(project.as_str()) => {
                    wb.update_quick(|q| q.step_open = Some(GuidedStepId::Samples));
                    wb.quick_start();
                }
                Ok(_) => {}
                Err(err) => wb
                    .guide
                    .design
                    .update(|d| d.reads_error = Some(format!("{err:#}"))),
            }
        });
    }
}

/// A file of the plan, whole, in base64, read in pieces as downloads are.
async fn read_base64(daemon: &crate::daemon::Daemon, path: &str) -> anyhow::Result<String> {
    use base64::Engine as _;
    let mut bytes = Vec::new();
    loop {
        let piece = daemon
            .call::<sandhill_proto::FileBytes>(Call::ReadBytes {
                path: path.to_owned(),
                offset: bytes.len() as u64,
                limit: None,
            })
            .await?;
        let data = base64::engine::general_purpose::STANDARD.decode(&piece.data)?;
        let done = data.is_empty() || bytes.len() + data.len() >= piece.size as usize;
        bytes.extend(data);
        if done {
            break;
        }
    }
    Ok(base64::engine::general_purpose::STANDARD.encode(bytes))
}

/// The check aid's commands (`guide design-…`), each doing what its click
/// does: `design-samples cells|tissue|whole-blood`, `design-kept
/// fresh|frozen|ffpe`, `design-rich on|off`, `design-tubes
/// rna-tubes|ordinary|not-yet`, `design-organism
/// human|mouse|zebrafish|rat|own`, `design-find
/// changed|low-expressed|splicing|new-transcripts`, `design-rna
/// mrna|all|small`, `design-amount over-100|10-to-100|under-10|not-measured`,
/// `design-quality rin-over-7|…|not-measured`, `design-group N NAME COUNT`
/// (from 1), `design-add-group`, `design-remove-group N`, `design-paired
/// on|off`, `design-collected at-once|in-batches`, `design-batches N|none`
/// (set as Batches' − and + would), `design-work-it-out`
/// (its panel opened or closed), `design-fold 1.5|2|3`, `design-variation
/// inbred|people|not-sure`, `design-fill-in`, `design-sheet` (Make the
/// Sheet), `design-open-sheet`, `design-reads-folder PATH` (a plan's
/// Your reads, the folder as if chosen), `design-use-reads`,
/// `design-use-counts PATH`, `design-state`; for ATAC-seq `design-cells
/// 50000-or-more|5000-to-50000|under-5000|not-counted` and `design-mito
/// on|off`, and `design-find open-regions|footprints|nucleosomes`; for
/// ChIP-seq, CUT&RUN and CUT&Tag `design-method
/// chip-seq|cut-run|cut-tag|not-decided`, `design-antibody NAME`,
/// `design-target factor|sharp-mark|broad-mark`, `design-control
/// igg|input-dna`, `design-chip-cells
/// 1-million-or-more|100000-to-1-million|5000-to-100000|under-5000|not-counted`
/// and `design-across no|yes` (`design-kept` takes `fixed`); for a plan's
/// Your reads `design-reads-host HOST` (Count on:'s device).
pub fn check(wb: &Workbench, cmd: &str, arg: &str) -> Result<Option<String>, String> {
    fn wire<T: serde::de::DeserializeOwned>(arg: &str) -> Result<T, String> {
        serde_json::from_value(serde_json::Value::String(arg.to_string()))
            .map_err(|e| format!("{arg:?}: {e}"))
    }
    let on = || match arg {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => Err(format!("on|off, not {arg:?}")),
    };
    match cmd {
        "design-samples" => {
            let v = wire(arg)?;
            wb.design_change(|a| a.samples = Some(v));
        }
        "design-kept" => {
            let v = wire(arg)?;
            wb.design_change(|a| a.kept = Some(v));
        }
        "design-rich" => {
            let v = on()?;
            wb.design_change(|a| a.rich_in_blood = v);
        }
        "design-tubes" => {
            let v = wire(arg)?;
            wb.design_change(|a| a.collected_in = Some(v));
        }
        "design-organism" => {
            let v: sandhill_proto::DesignOrganism = wire(arg)?;
            wb.guide.design.update(|d| {
                d.other_organism = !matches!(
                    v,
                    sandhill_proto::DesignOrganism::Human | sandhill_proto::DesignOrganism::Mouse
                )
            });
            wb.design_change(|a| a.organism = Some(v));
        }
        "design-find" => {
            let v = wire(arg)?;
            wb.design_change(|a| a.find = Some(v));
        }
        "design-rna" => {
            let v = wire(arg)?;
            wb.design_change(|a| a.rna = Some(v));
        }
        "design-amount" => {
            let v = wire(arg)?;
            wb.design_change(|a| a.amount = Some(v));
        }
        "design-quality" => {
            let v = wire(arg)?;
            wb.design_change(|a| a.quality = Some(v));
        }
        "design-group" => {
            let mut parts = arg.splitn(3, ' ');
            let (Some(n), Some(name), Some(count)) = (parts.next(), parts.next(), parts.next())
            else {
                return Err("design-group N NAME COUNT".into());
            };
            let ix = n
                .parse::<usize>()
                .map_err(|e| format!("{n:?}: {e}"))?
                .checked_sub(1)
                .ok_or("groups count from 1")?;
            let count: u32 = count.parse().map_err(|e| format!("{count:?}: {e}"))?;
            let name = name.replace('_', " ");
            wb.design_change(|a| {
                while a.groups.len() <= ix {
                    let n = a.groups.len() + 1;
                    a.groups.push(DesignGroup::new(&format!("Group {n}"), 3));
                }
                a.groups[ix] = DesignGroup::new(&name, count);
            });
        }
        "design-add-group" => wb.design_add_group(),
        "design-remove-group" => {
            let n: usize = arg.parse().map_err(|e| format!("{arg:?}: {e}"))?;
            wb.design_remove_group(n.saturating_sub(1));
        }
        "design-paired" => {
            let v = on()?;
            wb.design_change(|a| a.paired = v);
        }
        "design-collected" => {
            let v = wire(arg)?;
            wb.design_change(|a| a.collected = Some(v));
        }
        "design-batches" => {
            let n = match arg {
                "none" => None,
                n => Some(n.parse::<u32>().map_err(|e| format!("{arg:?}: {e}"))?),
            };
            wb.design_change(|a| a.batches = n.map(|n| n.clamp(2, a.batch_units().max(2))));
        }
        "design-work-it-out" => wb.guide.design.update(|d| d.work_it_out = !d.work_it_out),
        "design-fold" => {
            let fold: f64 = arg.parse().map_err(|e| format!("{arg:?}: {e}"))?;
            wb.design_change(|a| {
                let variation = a
                    .work_it_out
                    .map_or(sandhill_proto::DesignVariation::People, |w| w.variation);
                a.work_it_out = Some(sandhill_proto::WorkItOutChoice { fold, variation });
            });
        }
        "design-variation" => {
            let variation = wire(arg)?;
            wb.design_change(|a| {
                let fold = a.work_it_out.map_or(2.0, |w| w.fold);
                a.work_it_out = Some(sandhill_proto::WorkItOutChoice { fold, variation });
            });
        }
        "design-cells" => {
            let v = wire(arg)?;
            wb.design_change(|a| a.cells = Some(v));
        }
        "design-mito" => {
            let v = on()?;
            wb.design_change(|a| a.mito_rich = v);
        }
        // ChIP-seq, CUT&RUN and CUT&Tag (phase 5 of chip-cut-plan.md).
        "design-method" => {
            let v = wire(arg)?;
            wb.design_change(|a| a.chip.get_or_insert_with(Default::default).method = Some(v));
        }
        "design-antibody" => {
            wb.guide.design_antibody.set(arg.to_string());
            wb.design_antibody_done();
        }
        "design-target" => {
            let v = wire(arg)?;
            wb.design_change(|a| a.chip.get_or_insert_with(Default::default).target = Some(v));
        }
        "design-control" => {
            let v = wire(arg)?;
            wb.design_change(|a| a.chip.get_or_insert_with(Default::default).control = Some(v));
        }
        "design-chip-cells" => {
            let v = wire(arg)?;
            wb.design_change(|a| a.chip.get_or_insert_with(Default::default).cells = Some(v));
        }
        "design-across" => {
            let v = wire(arg)?;
            wb.design_change(|a| a.chip.get_or_insert_with(Default::default).across = Some(v));
        }
        "design-reads-host" => wb.design_choose_reads_host(arg.to_string()),
        "design-fill-in" => wb.design_fill_in(),
        "design-reads-folder" => wb.design_find_reads(arg.to_string()),
        "design-use-reads" => wb.design_use_reads(),
        "design-use-counts" => wb.design_use_counts_at(arg.to_string()),
        "design-sheet" => wb.design_make_sheet(),
        "design-open-sheet" => wb.design_open_sheet(),
        "design-state" => {
            let d = wb.guide.design.get_untracked();
            return Ok(Some(format!(
                ": complete {}, saving {}, making {}, summary {:?}, made {:?}, error {:?}",
                d.answers.as_ref().is_some_and(DesignAnswers::complete),
                d.saving,
                d.making,
                d.advice.as_ref().map(|a| a.summary.clone()),
                d.made.as_ref().map(|s| (s.pdf.clone(), s.note.clone())),
                d.error
            )));
        }
        _ => return Err(format!("unknown Experiment design command {cmd:?}")),
    }
    Ok(None)
}

#[cfg(test)]
mod bench_tests;
#[cfg(test)]
mod chip_tests;
#[cfg(test)]
mod tests;
