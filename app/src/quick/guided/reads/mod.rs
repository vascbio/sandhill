//! A bulk analysis from FASTQ files (Juanjose, 2026-11-27;
//! `docs/design/fastq-bulk-plan.md`, phase 1; drawn in
//! `docs/design/ui/fastq-bulk/screens-page.html`): the Guide's Your reads
//! and Count the reads, worked by the background program on the device
//! that holds the reads (`docs/protocol.md`, Bulk RNA-seq from FASTQ).
//!
//! - `words`: every line, made from the background program's numbers;
//! - `view`: the two steps' pages and footers, drawn from plain values so
//!   each state is tested without a window;
//! - `run`: the workbench's side: the review, Start, Stop, Continue
//!   Counting, following the count, and handing its table to Your
//!   samples;
//! - `pipeline`: Count the reads' second way, the full pipeline
//!   (nf-core/rnaseq) on servers (FASTQ phase 4);
//! - `quality`: Read quality, for either way, from the background
//!   program's measurements;
//! - `compare`: both counts side by side at the end of Read quality, with
//!   Use These Counts (FASTQ phase 4b).

pub(crate) mod atac;
pub mod banners;
pub(crate) mod cells;
pub mod check;
pub mod compare;
pub mod experiments;
pub mod failures;
pub(crate) mod metro;
pub mod pipeline;
pub mod quality;
pub(crate) mod reference_send;
pub(crate) mod references;
pub mod run;
pub mod view;
pub mod words;

#[cfg(test)]
pub(crate) mod tests;

use sandhill_proto::{
    GuidedAnalysis, GuidedInputRole, GuidedKind, GuidedStatus, GuidedStepId, ReadsCleanupPlan,
    ReadsFound, ReadsOptions, ReadsPlan, ReadsRunState, ReadsSample, ReadsSheet, ReadsStage,
};

/// The analysis starts from FASTQ files.
pub fn is_reads(analysis: &GuidedAnalysis) -> bool {
    analysis.reads.is_some()
}

/// The counts are there: Count the reads finished, fully or with some
/// samples failed, and the table the record names (the quick count's or
/// the full pipeline's) is the `counts` input.
pub fn counted(analysis: &GuidedAnalysis) -> bool {
    analysis
        .steps
        .iter()
        .find(|s| s.id == count_step(analysis))
        .is_some_and(|s| matches!(s.status, GuidedStatus::Done | GuidedStatus::Warning))
        && if is_cell_reads(analysis) {
            analysis
                .inputs
                .iter()
                .any(|input| input.role == GuidedInputRole::CellRanger)
        } else {
            analysis.reads_counts().is_some()
        }
}

/// An experiment's analysis made from a run of several: where it was
/// counted (`docs/design/experiment-groups-plan.md`, section 3.4).
pub fn made_from(analysis: &GuidedAnalysis) -> Option<&sandhill_proto::CountedIn> {
    analysis
        .reads
        .as_ref()
        .and_then(|reads| reads.counted_in.as_deref())
}

pub fn is_cell_reads(analysis: &GuidedAnalysis) -> bool {
    analysis.kind == GuidedKind::SingleCell && is_reads(analysis)
}

pub fn state_has_counts(state: &ReadsRunState) -> bool {
    state.counts.is_some() || state.completed_samples > 0 && !state.assignments_wait_for_counts
}

/// The step that makes the counts: Count the reads, or for ATAC-seq Find
/// the peaks, whose hand-over makes the region counts the `counts` input.
pub fn count_step(analysis: &GuidedAnalysis) -> GuidedStepId {
    if analysis.kind.peaks() {
        GuidedStepId::FindPeaks
    } else {
        GuidedStepId::CountReads
    }
}

/// Steps after the counting step wait for the counts.
pub fn waits_for_counts(analysis: &GuidedAnalysis, id: GuidedStepId) -> bool {
    if !is_reads(analysis) || counted(analysis) {
        return false;
    }
    let order = analysis.step_order();
    let at = |id| order.iter().position(|s| *s == id);
    let counting = count_step(analysis);
    // ATAC-seq's Read quality reads the run's own measurements.
    !(counting == GuidedStepId::FindPeaks && id == GuidedStepId::ReadQuality)
        && matches!((at(id), at(counting)), (Some(a), Some(c)) if a > c)
}

/// The Guide header's chips for a FASTQ analysis: one for the reads
/// folder (not one per file) and one for the sample sheet.
pub fn header_chips(analysis: &GuidedAnalysis) -> Option<Vec<(&'static str, String)>> {
    let selection = &analysis.reads.as_ref()?.selection;
    let files = analysis
        .inputs
        .iter()
        .filter(|i| i.role == sandhill_proto::GuidedInputRole::Fastq)
        .count();
    let folder = words::common_folder(selection).unwrap_or_default();
    let mut chips = vec![(
        "folder",
        format!(
            "{} · {files} FASTQ {}",
            words::file_name(&folder),
            if files == 1 { "file" } else { "files" }
        ),
    )];
    if let Some(sheet) = &selection.sample_sheet {
        chips.push(("table", words::file_name(sheet).to_string()));
    }
    Some(chips)
}

/// The header's facts after the kind: "human, GENCODE 50 · 12 samples".
pub fn header_facts(analysis: &GuidedAnalysis) -> Option<String> {
    let reads = analysis.reads.as_ref()?;
    let reference = if let Some(used) = &reads.reference {
        format!("{}, {}", used.organism_name(), words::release_name(used))
    } else if let Some(choice) = &reads.selection.reference {
        words::choice_name(choice)
    } else {
        let organism = reads.selection.organism;
        format!("{}, {}", organism.name(), words::pinned_release(organism))
    };
    let n = reads
        .selection
        .samples
        .iter()
        .filter(|s| s.included)
        .count();
    // ChIP-seq: "4 samples and 4 controls".
    if analysis.chip().is_some() {
        let controls = reads.atac.as_ref().map_or(0, |atac| {
            atac.assignments
                .iter()
                .filter(|row| row.is_control())
                .filter(|row| {
                    reads
                        .selection
                        .samples
                        .iter()
                        .any(|s| s.included && s.name == row.sample)
                })
                .count()
        });
        let samples = n.saturating_sub(controls);
        return Some(format!(
            "{reference} · {samples} {} and {controls} {}",
            if samples == 1 { "sample" } else { "samples" },
            if controls == 1 { "control" } else { "controls" }
        ));
    }
    Some(format!(
        "{reference} · {n} {}",
        if is_cell_reads(analysis) {
            if n == 1 { "library" } else { "libraries" }
        } else if n == 1 {
            "sample"
        } else {
            "samples"
        }
    ))
}

/// Change…'s form under Count the reads: cores to use and keeping the
/// trimmed reads.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Choices {
    pub keep_trimmed: bool,
}

/// A conditions sheet's rows matched to the samples: exact names first,
/// then guesses the person confirms (as in GEO's matching table).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Matching {
    /// Sheet name → sample name, matched by the exact name.
    pub exact: Vec<(String, String)>,
    /// Sheet name → sample name, alike apart from case and punctuation.
    pub guesses: Vec<(String, String)>,
    /// The sheet's names that match no sample.
    pub unmatched: Vec<String>,
}

/// A name with only its letters and digits, in lower case: "KO1" and
/// "ko_1" are alike.
fn plain(name: &str) -> String {
    name.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// Matches a conditions sheet's names to the samples found.
pub fn match_sheet(sheet: &[String], samples: &[ReadsSample]) -> Matching {
    use std::collections::{HashMap, HashSet};
    let groups: HashSet<_> = samples.iter().map(ReadsSample::sample_name).collect();
    let by_library: HashMap<_, _> = samples
        .iter()
        .map(|row| (row.name.as_str(), row.sample_name()))
        .collect();
    let mut matched = Matching::default();
    let mut taken = HashSet::new();
    for name in sheet {
        if groups.contains(name.as_str()) {
            matched.exact.push((name.clone(), name.clone()));
            taken.insert(name.as_str());
        }
    }
    for name in sheet.iter().filter(|name| !groups.contains(name.as_str())) {
        let key = plain(name);
        let member_of = by_library.get(name.as_str());
        let mut alike = groups.iter().copied().filter(|group| {
            !taken.contains(group) && (plain(group) == key || member_of == Some(group))
        });
        if let (Some(group), None) = (alike.next(), alike.next()) {
            matched.guesses.push((name.clone(), group.to_owned()));
            taken.insert(group);
        } else {
            matched.unmatched.push(name.clone());
        }
    }
    matched
}

/// The sheet's unmatched names that call for a warning: not those of
/// planned samples that didn't come, which the plan's own line already
/// says are missing (Juanjose, 2026-12-07, question 902).
pub fn unexplained(unmatched: &[String], planned_missing: &[String]) -> Vec<String> {
    unmatched
        .iter()
        .filter(|name| !planned_missing.iter().any(|m| m.eq_ignore_ascii_case(name)))
        .cloned()
        .collect()
}

/// One window's FASTQ steps (`Guide::reads`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReadsGuide {
    pub single_cell: bool,
    /// Bulk RNA-seq's and ATAC-seq's samples whose `_1` and `_2` files may
    /// be two samples, each with its sentence (Q1172; ChIP-seq has its own
    /// in its draft).
    pub ends_differ: Vec<(String, String)>,
    pub(crate) atac: atac::AtacGuide,
    pub(crate) reference_picker: Option<references::Picker>,
    pub(crate) reference_transfer: Option<reference_send::Transfer>,
    pub cleanup: Option<ReadsCleanupPlan>,
    /// The quick count's Clean Up, asked in its row (its plan read first,
    /// so the line can say what was left behind).
    pub cleanup_asked: bool,
    /// Leave Out a Sample… asked in its row, for this failed sample.
    pub leave_out_asked: Option<String>,
    /// Use the Smaller Index: the next review asks for the smaller index.
    pub smaller_index: bool,
    /// The analysis these are about.
    pub project: Option<String>,
    /// What the background program last said of the count.
    pub state: Option<ReadsRunState>,
    pub state_error: Option<String>,
    /// The review's plan, once asked for.
    pub plan: Option<ReadsPlan>,
    pub planning: bool,
    pub plan_error: Option<String>,
    /// The options the next review asks with (Change…'s Apply).
    pub options: ReadsOptions,
    /// The review is open in place.
    pub reviewing: bool,
    pub show_script: bool,
    /// "I'm allowed to run this here", on a cluster's login node.
    pub allow_login_node: bool,
    /// Change…'s form, while open.
    pub choices: Option<Choices>,
    /// Stop asks in the footer's row.
    pub stop_asked: bool,
    /// Start, Stop or Continue Counting is on its way.
    pub sending: bool,
    pub action_error: Option<String>,
    /// The person pressed Stop in this window.
    pub stopped_by_you: bool,
    /// The sample being counted when Stop was pressed.
    pub stopped_at: Option<String>,
    /// Continue Counting was pressed with this many samples done.
    pub continued_from: Option<usize>,
    /// The state is being followed.
    pub following: bool,
    /// The reference's build date, from the background program's list.
    pub built_on: Option<String>,
    /// The reads folder read again, for the files set aside.
    pub found: Option<Result<ReadsFound, String>>,
    /// The conditions or nf-core sheet as read.
    pub sheet: Option<Result<ReadsSheet, String>>,
    /// Sheet names whose guesses were confirmed.
    pub confirmed: Vec<String>,
    /// The row whose name is being changed.
    pub renaming: Option<(usize, bool)>,
    /// Your reads' changes are being saved.
    pub saving: bool,
    pub save_error: Option<String>,
    /// The counts were handed to Your samples in this window.
    pub handed_over: bool,
    /// The way picked in this window: Use the Full Pipeline…, Use the
    /// Quick Count, Also Run the Full Pipeline… or a pill.
    pub way: Option<pipeline::Way>,
    /// The full pipeline's run, review and deletes.
    pub pipeline: pipeline::PipelineGuide,
    /// The quick count's Read quality, read when its counts wait beside
    /// the full pipeline's (the record holds the one in use).
    pub quick_quality: Option<sandhill_proto::ReadsQuality>,
    /// Both counts, side by side, once both ways have counted.
    pub comparison: Option<sandhill_proto::ReadsComparison>,
    pub comparison_error: Option<String>,
    /// The comparison's last read: an answer to an earlier one is dropped.
    pub compare_asked: u64,
    /// The changed genes were started from this window and haven't
    /// finished; after a failure they start again only from Try Again.
    pub compare_started: bool,
    /// The comparison is read again while its changed genes run.
    pub compare_following: bool,
    /// Use These Counts is on its way.
    pub choosing: bool,
    /// What went wrong choosing the counts, ticking the report's paragraph
    /// or starting the changed genes.
    pub choose_error: Option<String>,
    /// The way chosen with Use These Counts in this window.
    pub chosen: Option<pipeline::Way>,
    /// Several Experiments… opened the Experiment column in this window,
    /// before the samples are in two experiments
    /// (`docs/design/experiment-groups-plan.md`, section 3.1).
    pub experiments_open: bool,
    /// Where the experiments were guessed from, in this window.
    pub experiments_from: Option<sandhill_proto::ExperimentsFrom>,
    /// The row whose New Experiment… name is being typed.
    pub naming_experiment: Option<usize>,
    /// A run of several experiments: its Experiments step, as read.
    pub experiments: Option<Result<sandhill_proto::ReadsExperiments, String>>,
    /// Make, Move or Rename is on its way, and what went wrong.
    pub experiments_sending: bool,
    pub experiments_error: Option<String>,
    pub experiment_plan: Option<experiments::PlanPanel>,
    pub similarity: experiments::SimilarityPanel,
    /// The experiment whose new name is typed in the Experiments step.
    pub renaming_experiment: Option<String>,
    /// The sample whose New Experiment… name is typed there.
    pub experiment_for: Option<String>,
}

impl ReadsGuide {
    /// Cores alone chosen: the other choices stay as they are, Cells loaded
    /// and the files kept among them.
    fn use_cores(&mut self, cores: u32) {
        self.options.cores = Some(cores);
        self.action_error = None;
    }

    /// The count runs now.
    pub fn running(&self) -> bool {
        self.state.as_ref().is_some_and(|s| words::running(s.stage))
    }

    /// Counting has started at least once: the samples are fixed.
    pub fn started(&self) -> bool {
        self.state
            .as_ref()
            .is_some_and(|s| s.stage != ReadsStage::NotStarted || s.started_at.is_some())
    }

    /// The sheet's matching, for a conditions sheet.
    pub fn matching(&self, samples: &[ReadsSample]) -> Option<Matching> {
        match &self.sheet {
            Some(Ok(ReadsSheet::Conditions { samples: names, .. })) => {
                Some(match_sheet(names, samples))
            }
            _ => None,
        }
    }

    /// Guesses still to confirm.
    pub fn open_guesses(&self, samples: &[ReadsSample]) -> usize {
        self.matching(samples).map_or(0, |m| {
            m.guesses
                .iter()
                .filter(|(name, _)| !self.confirmed.contains(name))
                .count()
        })
    }
}
