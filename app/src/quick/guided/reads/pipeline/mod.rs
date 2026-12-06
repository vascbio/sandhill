//! The full pipeline, nf-core/rnaseq, on servers (FASTQ phase 4, Juanjose,
//! 2026-11-27; `docs/design/fastq-nfcore-plan.md`, drawn in
//! `docs/design/ui/fastq-nfcore/screens-page.html`): Count the reads'
//! second way, beside the quick count's pages without a seam, worked by
//! the background program on the server (`docs/protocol.md`, The full
//! pipeline).
//!
//! - `words`: every line, made from the background program's numbers;
//! - `view`: the pipeline's pages and footers, drawn from plain values so
//!   each state is tested without a window;
//! - `run`: the workbench's side: the review, Start, Stop, Continue
//!   Counting, the deletes, following the run and handing its table on.

pub(crate) mod atac;
pub mod run;
pub mod view;
pub mod words;

#[cfg(test)]
pub(super) mod tests;

use sandhill_proto::{
    GuidedAnalysis, PIPELINE_COUNTS, PipelineDeleteKind, PipelineDeletePlan, PipelineOptions,
    PipelinePlan, PipelineRunState, PipelineWorkFolders, READS_COUNTS, ReadsQuality,
};

use super::ReadsGuide;

/// How Count the reads counts: the quick count (fastp, Salmon, tximport)
/// or the full pipeline (nf-core/rnaseq).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Way {
    #[default]
    Quick,
    Pipeline,
}

/// What Count the reads and Read quality show: one way, or both counts with
/// the two pills, the picked one shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Showing {
    pub way: Way,
    pub two: bool,
}

/// A question asked in a row of the pipeline's pages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asking {
    /// Delete the alignments or the work folder?
    Delete(PipelineDeleteKind),
    /// Leave out a sample, after a failure?
    LeaveOut(String),
}

/// The full pipeline in one window (`ReadsGuide::pipeline`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PipelineGuide {
    /// What the background program last said of the run.
    pub state: Option<PipelineRunState>,
    pub state_error: Option<String>,
    /// The review's plan, once asked for.
    pub plan: Option<PipelinePlan>,
    pub planning: bool,
    pub plan_error: Option<String>,
    /// The options the next review asks with (Change…'s Apply).
    pub options: PipelineOptions,
    /// Where new work folders go on this server, for Change….
    pub work_folders: Option<PipelineWorkFolders>,
    /// The review is open in place.
    pub reviewing: bool,
    pub show_files: bool,
    /// "I'm allowed to run this here", on a cluster's login node.
    pub allow_login_node: bool,
    /// Change…'s form is open.
    pub choices: bool,
    /// Stop asks in the footer's row.
    pub stop_asked: bool,
    /// Start, Stop, Continue Counting or a delete is on its way.
    pub sending: bool,
    pub action_error: Option<String>,
    /// The person pressed Stop in this window.
    pub stopped_by_you: bool,
    /// Continue Counting was pressed in this window.
    pub continued: bool,
    /// The state is being followed.
    pub following: bool,
    /// The counts were handed to Your samples in this window.
    pub handed_over: bool,
    /// The question asked in a row, and the delete's plan once read.
    pub asking: Option<Asking>,
    pub delete_plan: Option<PipelineDeletePlan>,
    /// When this window started deleting the work folder (Unix seconds).
    pub deleting_since: Option<u64>,
    /// What this window deleted, with the bytes freed.
    pub freed: Vec<(PipelineDeleteKind, u64)>,
    /// The disks the work folder and the results are on, from the review
    /// ("/data").
    pub work_disk: Option<String>,
    pub results_disk: Option<String>,
    /// The full pipeline's Read quality, read when its counts aren't the
    /// analysis's (the record holds the one in use).
    pub quality: Option<ReadsQuality>,
    /// Download on This Mac and Send, open in place of the page.
    pub(crate) reference_transfer: Option<super::reference_send::Transfer>,
}

impl PipelineGuide {
    /// The run is at work now.
    pub fn running(&self) -> bool {
        self.state.as_ref().is_some_and(|s| words::running(s.stage))
    }

    /// The pipeline has started at least once.
    pub fn started(&self) -> bool {
        self.state.as_ref().is_some_and(words::started)
    }

    /// Its counts are handed over.
    pub fn counted(&self) -> bool {
        self.state.as_ref().is_some_and(|s| s.counts.is_some())
    }
}

/// The quick count has started, or its table is an input.
pub fn quick_started(analysis: &GuidedAnalysis, guide: &ReadsGuide) -> bool {
    guide.started()
        || analysis
            .inputs
            .iter()
            .any(|i| i.role.is_counts() && i.file == READS_COUNTS)
}

/// The full pipeline has started, or the record has its run.
pub fn pipeline_started(analysis: &GuidedAnalysis, guide: &ReadsGuide) -> bool {
    guide.pipeline.started()
        || analysis
            .reads
            .as_ref()
            .is_some_and(|r| r.pipeline.is_some())
}

/// The way whose table the analysis uses, once one is counted.
pub fn in_use(analysis: &GuidedAnalysis) -> Option<Way> {
    match analysis.reads_counts()? {
        PIPELINE_COUNTS => Some(Way::Pipeline),
        _ => Some(Way::Quick),
    }
}

/// What Count the reads shows. The full pipeline is offered on servers
/// only; once both ways have something, the two pills switch between them,
/// the picked one first, else the one in use, else the one running.
pub fn showing(analysis: &GuidedAnalysis, guide: &ReadsGuide, server: bool) -> Showing {
    if super::is_cell_reads(analysis) {
        return Showing {
            way: Way::Quick,
            two: false,
        };
    }
    let quick = quick_started(analysis, guide);
    let pipeline = pipeline_started(analysis, guide);
    let one = |way| Showing { way, two: false };
    let two = |way| Showing { way, two: true };
    match (quick, pipeline) {
        (true, true) => {
            two(guide
                .way
                .or_else(|| in_use(analysis))
                .unwrap_or(if guide.pipeline.running() {
                    Way::Pipeline
                } else {
                    Way::Quick
                }))
        }
        (true, false) if server && guide.way == Some(Way::Pipeline) => two(Way::Pipeline),
        (true, false) => one(Way::Quick),
        (false, true) if guide.way == Some(Way::Quick) => two(Way::Quick),
        (false, true) => one(Way::Pipeline),
        (false, false) if server => one(guide.way.unwrap_or_default()),
        (false, false) => one(Way::Quick),
    }
}

/// The header's last fact, naming the count in use: "full pipeline", or
/// "quick count" when both are there; a quick count alone keeps the
/// header as it was.
pub fn header_way(analysis: &GuidedAnalysis) -> Option<&'static str> {
    let both = analysis.inputs.iter().any(|i| i.file == READS_COUNTS)
        && analysis
            .reads
            .as_ref()
            .and_then(|r| r.pipeline.as_ref())
            .is_some_and(|p| p.counts.is_some());
    match in_use(analysis)? {
        Way::Pipeline => Some("full pipeline"),
        Way::Quick if both => Some("quick count"),
        Way::Quick => None,
    }
}
