//! The peak-finding review, progress and hand-over on the shared pipeline page.

use nsh_core::prelude::*;
use sandhill_proto::{
    AtacReview, GuidedOutcome, PipelineAction, PipelineBwaIndex, PipelineContainerKind,
    PipelineFailure, PipelineFailureKind, PipelinePlan, PipelineRunState, PipelineSampleProgress,
    PipelineSampleStage, PipelineSetupLine, PipelineSetupStep, PipelineStage,
    PipelineStarIndexState, PipelineStepState,
};

use super::view::{PipelineActions, PipelinePage};
use super::words::{self, Button, Failed, Mark, RefLine, all_ready, curly, first_sentence};
use crate::quick::guided::count;
use crate::quick::guided::reads::{
    atac::ONE_SAMPLE,
    view::{act, mark_line, muted, ok_line, top},
    words::{Device, reads_cell, threshold},
};
use crate::quick::guided::view::{
    beside_notes, column, look_at_note, result_table, row, t, text_tile,
};
use crate::quick::single_cell::python::download::decimal_size;
use crate::quick::view::{gp, small_button};
use crate::units::duration;
use crate::welcome::widgets::Kind;

pub(super) const CONTINUE: &str = "Continue Finding Peaks";
pub(super) const WITHOUT_TRACKS: &str = "Continue Without Group Tracks";
/// MACS3 is told the fragment length (Q1008).
pub(super) const WITH_FRAGMENT: &str = "Continue with 200 Bases";
pub(super) const SETUP: &str = "Set Up and Find Peaks";
/// Sandhill's count failed after nf-core/cutandrun ended (drawn as
/// `failures`, approved on 2026-12-09).
pub(super) const COUNT_AGAIN: &str = "Count Again";
pub(super) const COUNTS_NOTE: &str = "The region counts are featureCounts’ whole numbers, one column per sample in your names: the table Your samples opens.";
pub(super) const REGIONS_NOTE: &str = "Each region is named by its place, such as chr1:10001-10500, so the names stay the same if the pipeline runs again.";
/// ChIP-seq's done page (drawn as `done`, approved on 2026-12-08).
pub(super) const CHIP_COUNTS_NOTE: &str = "The peak counts are featureCounts’ whole numbers, one column per sample in your names. Controls have no column.";
pub(super) const PEAKS_NOTE: &str = "Each peak is named by its place, such as chr1:10001-10500, so the names stay the same if the pipeline runs again.";
pub(super) const NEXT: &str =
    "Read quality, the next step: how good each sample’s library is, by ENCODE’s marks.";
/// CUT&RUN's and CUT&Tag's done page (drawn as `done`, approved on
/// 2026-12-09).
pub(super) const CUT_COUNTS_NOTE: &str = "The peak counts are Sandhill’s: featureCounts, in the image nf-core/chipseq uses, counted each sample’s fragments in the merged peaks with nf-core/chipseq’s settings, one column per sample in your names. Controls have no column.";
pub(super) const SUMMIT_NOTE: &str =
    "SEACR gives no summit: each peak’s summit is the middle of its strongest stretch.";
pub(super) const CUT_NEXT: &str = "Read quality, the next step: how good each library is, by the advice of the method’s authors and nf-core.";

pub(super) fn resume_words(line: &str) -> String {
    line.replace("Continue Counting", CONTINUE)
}

fn build_time(seconds: u64) -> String {
    if seconds == 5_400 {
        "an hour and a half".into()
    } else {
        words::span(seconds)
    }
}

pub(super) fn index_time(index: &PipelineBwaIndex, device: &Device, tool: &str) -> String {
    match index.state {
        PipelineStarIndexState::BuiltByThisRun => format!(
            ", {} of it building the {tool} index, once on {}",
            build_time(index.build_seconds),
            device.label
        ),
        PipelineStarIndexState::BuildingElsewhere => format!(
            ", once {} has built the {tool} index",
            index
                .builder
                .as_ref()
                .map_or_else(|| "another analysis".into(), |name| format!("{name}’s run"))
        ),
        PipelineStarIndexState::Kept => String::new(),
    }
}

pub(super) fn server_warning(device: &Device, plan: &PipelinePlan) -> Option<String> {
    if plan.device_cores >= plan.minimum_cores
        && plan
            .memory_bytes
            .is_none_or(|bytes| bytes >= plan.minimum_memory_bytes)
    {
        return None;
    }
    let memory = plan
        .memory_bytes
        .map(|bytes| format!(" and {}", threshold(bytes)))
        .unwrap_or_default();
    Some(format!(
        "{} has {} cores{memory}, below the first estimate of {} cores and {}. The run can still work, more slowly, and a step may run out of memory; the first lab run sets the real line.",
        device.label,
        plan.device_cores,
        plan.minimum_cores,
        threshold(plan.minimum_memory_bytes)
    ))
}

pub(super) fn pipeline_lines(plan: &PipelinePlan) -> ((bool, String), Option<String>) {
    let p = &plan.pipeline;
    let commit: String = p.commit.chars().take(7).collect();
    let docker = plan
        .containers
        .chosen
        .as_ref()
        .is_some_and(|c| c.kind == PipelineContainerKind::Docker);
    let title = format!("{} {}", p.name, p.release);
    let peaks = words::peaks_word(
        plan.atac
            .as_ref()
            .and_then(|atac| atac.chip.as_ref())
            .map(|chip| chip.target),
    );
    // SEACR finds sharp and wide peaks alike: nf-core/cutandrun's defaults,
    // without the heat maps Sandhill doesn't show (Q1205).
    let with = if index_tool(plan) == "Bowtie2" {
        "with nf-core’s defaults, without its heat maps".to_owned()
    } else {
        format!("with nf-core’s defaults and {peaks}")
    };
    let first = if p.fetched && p.image_download_bytes == 0 && !docker {
        (
            true,
            format!(
                "{title} (commit {commit}), {with}: ready, with its tools’ images ({}).",
                decimal_size(p.image_bytes)
            ),
        )
    } else if p.fetched {
        (true, format!("{title} (commit {commit}), {with}: ready."))
    } else {
        (
            false,
            format!(
                "{title} at commit {commit}, {with}: from GitHub with its plugin, kept in ~/.sandhill/nextflow."
            ),
        )
    };
    let images = if docker {
        Some(format!(
            "The tools’ images, fetched by Docker the first time each tool runs: about {} in Docker’s own store.",
            decimal_size(p.image_bytes)
        ))
    } else if p.image_download_bytes > 0 {
        let folder = p
            .images_folder
            .as_ref()
            .map(|path| format!(", kept in {path}"))
            .unwrap_or_default();
        let ready = p.images.iter().filter(|i| i.ready).count();
        let others = match ready {
            0 => String::new(),
            1 => " The other one is there already.".into(),
            n => format!(" The other {n} are there already."),
        };
        Some(format!(
            "The tools’ images, {} sealed bundles fetched by Nextflow the first time each tool runs: about {}{folder}.{others}",
            p.images.iter().filter(|i| !i.ready).count(),
            decimal_size(p.image_download_bytes)
        ))
    } else {
        None
    };
    (first, images)
}

/// The aligner whose index the reviewed pipeline keeps: BWA, or Bowtie2
/// for nf-core/cutandrun.
pub(super) fn index_tool(plan: &PipelinePlan) -> &'static str {
    sandhill_proto::PipelineName::from_nf_core(&plan.pipeline.name)
        .map_or("BWA", sandhill_proto::PipelineName::index_tool)
}

/// The CUT&RUN suspect list's line (drawn as `review`).
pub(super) const SUSPECTS: &str = "The CUT&RUN suspect list for hg38 (Nordin and others, 2023): 1,049 places where negative controls keep giving peaks, the whole mitochondrial chromosome among them. Shipped with Sandhill; it and the annotation are cut to the genome’s own sequences.";

pub(super) fn reference_lines(
    device: &Device,
    plan: &PipelinePlan,
    atac: &AtacReview,
) -> Vec<RefLine> {
    let tool = index_tool(plan);
    let cut = tool == "Bowtie2";
    let reference = &plan.reference;
    let title = words::reference_title(&reference.reference);
    let mut lines = vec![
        if reference.download_bytes == 0 && reference.copy_bytes == 0 {
            RefLine::Ready(format!(
                "{title}: the genome and the annotation are ready, in {}.",
                reference.folder
            ))
        } else {
            RefLine::Plain(format!(
                "{title}: the genome and the annotation are prepared in {} before the pipeline starts.",
                reference.folder
            ))
        },
    ];
    if atac
        .reference_files
        .iter()
        .any(|f| f.source.contains("ENCFF356LFX"))
        && atac
            .reference_files
            .iter()
            .any(|f| f.source.contains("ENCFF766FGL"))
    {
        lines.push(RefLine::Ready("ENCODE’s GRCh38 problem regions (ENCFF356LFX) and gene starts (ENCFF766FGL), shipped with Sandhill; the annotation is filtered to the genome’s own sequences.".into()));
    } else if cut {
        let suspects = atac
            .reference_files
            .iter()
            .find(|f| f.label == "Problem regions");
        if suspects.is_some_and(|f| f.path.contains("hg38")) {
            lines.push(RefLine::Ready(SUSPECTS.into()));
        } else if let Some(file) = suspects {
            lines.push(RefLine::Ready(format!(
                "The CUT&RUN suspect list (Nordin and others, 2023), shipped with Sandhill: {}.",
                file.path
            )));
        }
    } else if atac.chip.is_some()
        && atac
            .reference_files
            .iter()
            .any(|f| f.source.contains("ENCFF356LFX"))
    {
        lines.push(RefLine::Ready("ENCODE’s GRCh38 problem regions (ENCFF356LFX), shipped with Sandhill; it and the annotation are cut to the genome’s own sequences.".into()));
    } else {
        for file in &atac.reference_files {
            let detail = format!("{}: {}.", file.label, file.path);
            lines.push(if file.ready {
                RefLine::Ready(detail)
            } else {
                RefLine::Plain(detail)
            });
        }
    }
    let index = &atac.bwa_index;
    lines.push(match index.state {
        PipelineStarIndexState::Kept => {
            let detail = [
                index.bytes.map(decimal_size),
                index.built_on.as_ref().map(|d| format!("built {d}")),
                index.built_by.as_ref().map(|name| format!("by {name}")),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(", ")
            .replace(", by ", " by ");
            let kept = if detail.is_empty() {
                "kept.".into()
            } else {
                format!("kept ({detail}).")
            };
            // One BWA index for both kinds (Juanjose, 2026-12-08, Q1011).
            let shared = if cut {
                " Nothing to build."
            } else if atac.chip.is_some() {
                " Bulk ATAC-seq and ChIP-seq share it."
            } else {
                ""
            };
            RefLine::Ready(format!("{tool} index: {kept}{shared}"))
        }
        PipelineStarIndexState::BuiltByThisRun if cut => RefLine::Plain(format!(
            "Bowtie2 index: none on {} yet. This run builds it, about {} in {}, and Sandhill keeps it for later CUT&RUN and CUT&Tag runs.",
            device.label,
            words::round_size(index.build_bytes),
            build_time(index.build_seconds),
        )),
        PipelineStarIndexState::BuiltByThisRun => RefLine::Plain(format!(
            "BWA index: built by this run, then kept. About {} and {}, once on {}.",
            words::round_size(index.build_bytes),
            build_time(index.build_seconds),
            device.label,
        )),
        PipelineStarIndexState::BuildingElsewhere => {
            let who = index.builder.as_ref().map_or_else(
                || "another analysis".to_string(),
                |name| format!("{name}’s run"),
            );
            let age = index
                .builder_started_at
                .map_or_else(String::new, |started| {
                    let elapsed = super::run::now().saturating_sub(started);
                    format!(", started {} ago", words::span(elapsed))
                });
            RefLine::Busy(format!(
                "{tool} index: being built by {who}{age}. This run waits for it, then uses it."
            ))
        }
    });
    let mut details = Vec::new();
    if let Some(size) = atac.macs_gsize.filter(|_| !cut) {
        if let Some(shortest) = atac.read_length
            && reference.reference.origin.is_gencode()
        {
            let length = sandhill_proto::deeptools_read_length(shortest);
            let nearest = if length == shortest {
                String::new()
            } else {
                format!(", the nearest to the shortest reads here ({shortest} bases)")
            };
            details.push(format!(
                "Effective genome size: {}, deepTools’ value for {length}-base reads{nearest}.",
                count(size)
            ));
        } else {
            details.push(format!("Effective genome size: {}.", count(size)));
        }
    }
    if let Some(chromosome) = &atac.mito_name {
        if cut {
            details.push(format!("Mitochondrial chromosome: {chromosome}, named for nf-core. Read quality counts its fragments; the suspect list then leaves them out of the peaks and tracks."));
        } else {
            details.push(format!("Mitochondrial chromosome: {chromosome}."));
        }
    }
    if !details.is_empty() {
        lines.push(RefLine::Plain(details.join(" ")));
    }
    lines
}

pub(super) fn setup_line(
    line: &PipelineSetupLine,
    page: &PipelinePage,
    state: &PipelineRunState,
) -> Option<(Mark, String)> {
    use PipelineSetupStep as S;
    use PipelineStepState as T;
    let mark = match line.state {
        T::Done => Mark::Done,
        T::Running => Mark::Busy,
        T::Waiting | T::Failed => Mark::Waiting,
    };
    let release = format!("{} {}", page.release.0, page.release.1);
    let text = match (line.step, line.state) {
        (S::InstallingNextflow, T::Done) => "sandhill-nextflow: ready.".into(),
        (S::FetchingPipeline, T::Done) => format!("{release}: fetched, with its plugin."),
        (S::FetchingPipeline, _) => format!("Fetching {release} and its plugin"),
        // ChIP-seq has no gene starts: its review's line, as run.
        (S::PreparingReference, T::Done) if page.chip() => "Reference prepared: the annotation and ENCODE’s problem regions cut to the genome’s own sequences.".into(),
        (S::PreparingReference, T::Done) if page.cut() => "Reference prepared: the annotation and the CUT&RUN suspect list cut to the genome’s own sequences.".into(),
        (S::PreparingReference, _) if page.cut() => "Preparing the reference for Bowtie2".into(),
        (S::BuildingBowtie2Index, T::Done) => "Bowtie2 index: built.".into(),
        (S::BuildingBowtie2Index, _) => {
            let seconds = page.guide.plan.as_ref().and_then(|plan| plan.atac.as_ref()).map_or(900, |atac| atac.bwa_index.build_seconds);
            format!("Building the {} Bowtie2 index, once on {}: about {}.", page.organism, page.device.label, time(seconds))
        }
        (S::KeepingBowtie2Index, T::Done) => "Bowtie2 index: kept for later CUT&RUN and CUT&Tag runs.".into(),
        (S::KeepingBowtie2Index, _) => "Then keeping it for later runs.".into(),
        (S::WaitingForBowtie2Index, T::Done) => return None,
        (S::WaitingForBowtie2Index, _) => "Waiting for the Bowtie2 index another analysis is building".into(),
        (S::PreparingReference, T::Done) => "Reference prepared: the annotation filtered to the genome’s own sequences, the problem regions and the gene starts.".into(),
        (S::PreparingReference, _) => "Preparing the reference for BWA".into(),
        (S::BuildingBwaIndex, T::Done) => "BWA index: built.".into(),
        (S::BuildingBwaIndex, _) => {
            let seconds = page.guide.plan.as_ref().and_then(|plan| plan.atac.as_ref()).map_or(5_400, |atac| atac.bwa_index.build_seconds);
            format!("Building the BWA index for the {} genome, once on {}: about {}.", page.organism, page.device.label, time(seconds))
        }
        (S::KeepingBwaIndex, T::Done) => "BWA index: kept for later runs.".into(),
        (S::KeepingBwaIndex, _) => "Then keeping it for later runs.".into(),
        (S::WaitingForBwaIndex, T::Done) => return None,
        (S::WaitingForBwaIndex, _) => "Waiting for the BWA index another analysis is building".into(),
        (S::GettingImages, T::Running) if state.atac.as_ref().is_some_and(|atac| atac.image_counts.is_some()) => {
            let (n, total) = state.atac.as_ref()?.image_counts?;
            if let Some((done, expected)) = line.bytes.zip(line.total_bytes) {
                let amount = decimal_size(done);
                let total_size = decimal_size(expected);
                let done = if amount.ends_with(" GB") && total_size.ends_with(" GB") { amount.trim_end_matches(" GB") } else { &amount };
                format!("The tools’ images: {n} of {total} ({done} of {total_size}).")
            } else { format!("The tools’ images: {n} of {total}.") }
        }
        _ => return words::setup_line(line, &page.device, &release, &page.organism),
    };
    Some((mark, text))
}

pub(super) fn bwa_kept(page: &PipelinePage, state: &PipelineRunState) -> Option<String> {
    let atac = state.atac.as_ref()?;
    atac.bwa_index.as_ref()?;
    let reference = page.reference.as_ref()?;
    let title = format!(
        "{} reference {}",
        words::capital(&page.organism),
        words::release_name(reference)
    );
    let tool = if page.cut() { "Bowtie2" } else { "BWA" };
    let Some(seconds) = atac.bwa_build_seconds else {
        // ChIP-seq on the index Bulk ATAC-seq left (Q1011): who built it
        // and when, from the review (drawn as `running`).
        if page.chip()
            && let Some(index) = page
                .guide
                .plan
                .as_ref()
                .and_then(|plan| plan.atac.as_ref())
                .map(|atac| &atac.bwa_index)
        {
            let who = if index.folder.contains("atacseq") {
                "the BWA index Bulk ATAC-seq built"
            } else {
                "the kept BWA index"
            };
            let on = index
                .built_on
                .as_ref()
                .map(|date| format!(" on {date}"))
                .unwrap_or_default();
            return Some(format!(
                "{title}: {who}{on}, kept for later runs. Nothing was built."
            ));
        }
        return Some(format!("{title}: {tool} index kept for later runs."));
    };
    if page.cut() {
        // Drawn as `running`: built by this run, kept for later runs.
        return Some(format!(
            "{title}: this run built the Bowtie2 index in {}. It is kept for later CUT&RUN and CUT&Tag runs.",
            time(seconds)
        ));
    }
    let date = match atac.bwa_built_on.as_deref() {
        Some(date) if date != words::date_of(page.now) => format!("on {date}"),
        _ => "today".into(),
    };
    Some(format!(
        "{title}: BWA index built {date} in {}, and kept for later runs.",
        time(seconds)
    ))
}

fn time(seconds: u64) -> String {
    duration(seconds.saturating_mul(1000) as i64)
}

fn setting_up(state: &PipelineRunState) -> Option<&'static str> {
    use PipelineSetupStep as S;
    let active = |step| {
        state
            .setup
            .iter()
            .any(|line| line.step == step && line.state == PipelineStepState::Running)
    };
    // Nextflow fetches each tool's image when its step first runs, so
    // once the samples are under way the images come step by step: the
    // run is no longer setting up, and the images' own line keeps the
    // count (seen on ENCODE's CTCF run, 2026-12-08).
    let samples_started = state
        .samples
        .iter()
        .any(|row| row.stage != PipelineSampleStage::Waiting);
    match state.stage {
        PipelineStage::InstallingNextflow => Some("making sandhill-nextflow"),
        PipelineStage::DownloadingGenome => Some("the reference"),
        PipelineStage::WaitingForBwaIndex => Some("waiting for the BWA index"),
        PipelineStage::WaitingForBowtie2Index => Some("waiting for the Bowtie2 index"),
        _ if active(S::BuildingBowtie2Index) => Some("the Bowtie2 index"),
        _ => match (active(S::GettingImages), active(S::BuildingBwaIndex)) {
            (true, true) => Some("the tools’ images and the BWA index"),
            (true, false) if !samples_started => Some("the tools’ images"),
            (true, false) => None,
            (false, true) => Some("the BWA index"),
            _ if active(S::FetchingPipeline) || state.stage == PipelineStage::Starting => {
                Some("the pipeline")
            }
            _ => None,
        },
    }
}

/// A ChIP-seq control's row in the run.
pub(super) fn is_control(row: &PipelineSampleProgress) -> bool {
    row.atac
        .as_ref()
        .is_some_and(|atac| atac.sample.assignment.is_control())
}

/// The samples' rows done and in all, without the controls; and the
/// controls', when the run has any (ChIP-seq).
fn counted(state: &PipelineRunState) -> ((usize, usize), Option<(usize, usize)>) {
    let controls: Vec<_> = state.samples.iter().filter(|r| is_control(r)).collect();
    if controls.is_empty() {
        return ((state.completed_samples, state.samples.len()), None);
    }
    let done = |rows: &[&PipelineSampleProgress]| {
        rows.iter()
            .filter(|row| row.stage == PipelineSampleStage::Done)
            .count()
    };
    let samples: Vec<_> = state.samples.iter().filter(|r| !is_control(r)).collect();
    (
        (done(&samples), samples.len()),
        Some((done(&controls), controls.len())),
    )
}

pub(super) fn top_line(state: &PipelineRunState, continued: bool) -> String {
    let ((done, n), controls) = counted(state);
    let all_done = state.completed_samples == state.samples.len();
    let total = match controls {
        Some((c_done, c_n)) => {
            format!("{done} of {n} samples and {c_done} of {c_n} controls done")
        }
        None => format!("{done} of {n} samples done"),
    };
    let mut parts = Vec::new();
    if let Some(setup) = setting_up(state) {
        parts.push(format!("Setting up: {setup}"));
    }
    parts.push(total);
    if all_done && n > 0 {
        parts.push("the study’s last steps".into());
    } else if parts.len() == 1 {
        for (stage, label) in [
            (PipelineSampleStage::FindingPeaks, "finding peaks"),
            (PipelineSampleStage::Filtering, "filtering"),
            (PipelineSampleStage::Aligning, "aligning"),
            (PipelineSampleStage::Trimming, "trimming"),
            (PipelineSampleStage::Checking, "checking the reads"),
        ] {
            let n = state
                .samples
                .iter()
                .filter(|row| row.stage == stage && !row.retrying)
                .count();
            if n > 0 {
                parts.push(format!("{n} {label}"));
            }
        }
    }
    parts.push(format!(
        "{} {}",
        time(state.elapsed_seconds),
        if continued {
            "since you continued"
        } else {
            "so far"
        }
    ));
    if let Some(left) = state.estimated_remaining_seconds {
        parts.push(format!("about {} left", time(left)));
    }
    parts.join(" · ")
}

pub(super) fn footer_running(state: &PipelineRunState) -> String {
    if let Some(setting_up) = setting_up(state) {
        let setting_up = if setting_up == "the tools’ images and the BWA index" {
            "the BWA index"
        } else {
            setting_up
        };
        format!("Setting up: {setting_up}")
    } else if state.completed_samples == state.samples.len() && !state.samples.is_empty() {
        "Finding peaks: the study’s last steps".into()
    } else {
        let ((done, n), _) = counted(state);
        format!("Finding peaks: {done} of {n} samples done")
    }
}

pub(crate) fn rail_line(state: &PipelineRunState) -> Option<String> {
    let ((found, kept), _) = counted(state);
    Some(match state.stage {
        PipelineStage::NotStarted => return None,
        PipelineStage::Done => format!(
            "Peaks in {found} of {kept} samples in {}",
            time(state.elapsed_seconds)
        ),
        PipelineStage::Stopped | PipelineStage::Failed => {
            format!("Stopped: {found} of {kept} done")
        }
        _ if setting_up(state).is_some() => "Setting up".into(),
        _ => format!("{found} of {kept} samples done"),
    })
}

pub(super) fn failure(
    f: &PipelineFailure,
    state: &PipelineRunState,
    page: &PipelinePage,
) -> Failed {
    use PipelineFailureKind as K;
    let step_log = f.step_log.clone().map(Button::StepLog);
    let footer = match (f.kind, f.sample.as_deref()) {
        (K::TooFewReads, Some(sample)) => {
            format!("{sample} had too few reads left after trimming.")
        }
        (K::NoPeaks, Some(sample)) if page.chip() => format!("No peaks were found in {sample}."),
        (K::NoPeaks, Some(sample)) => format!("No open places were found in {sample}."),
        (K::FragmentLength, Some(sample)) => {
            format!("MACS3 couldn’t measure {sample}’s fragment length.")
        }
        (K::NoReadsAligned, Some(sample)) if page.cut() => {
            format!("No fragment of {sample} was left for SEACR.")
        }
        (K::NoReadsAligned, Some(sample)) => {
            format!("No reads of {sample} were left after aligning.")
        }
        (K::CountFailed, _) => first_sentence(&f.message),
        (K::DamagedFastq, Some(sample)) if f.actions.contains(&PipelineAction::ChooseControl) => {
            format!("{sample}’s reads end in the middle of a read.")
        }
        (K::Tools, _) => "Nextflow couldn’t load the pinned pipeline.".into(),
        (K::StepFailed, _) => f
            .message
            .split_once(". ")
            .map_or_else(|| first_sentence(&f.message), |(_, detail)| curly(detail)),
        _ => first_sentence(&f.message),
    };
    let mut out = Failed {
        top: None,
        message: Some(curly(&f.message)),
        advice: (!f.advice.is_empty()).then(|| curly(&f.advice)),
        buttons: Vec::new(),
        footer,
        resume: f.actions.contains(&PipelineAction::Continue),
    };
    match f.kind {
        K::DamagedFastq if f.actions.contains(&PipelineAction::ChooseControl) => {
            out.buttons.push(Button::ChooseControl);
            out.buttons.extend(step_log);
        }
        K::FragmentLength => {
            if state.samples.len() > 1 {
                out.buttons.push(Button::LeaveOut);
            }
            out.buttons.extend(step_log);
            out.resume = false;
        }
        K::TooFewReads | K::NoPeaks | K::DamagedFastq | K::NoReadsAligned => {
            if state.samples.len() > 1 && f.sample.is_some() {
                out.buttons.push(Button::LeaveOut);
            }
            if matches!(f.kind, K::NoPeaks | K::NoReadsAligned) {
                out.resume = f
                    .sample
                    .as_ref()
                    .is_some_and(|sample| state.left_out.iter().any(|left| &left.sample == sample));
            }
            out.buttons.extend(step_log);
        }
        K::GroupTrackMemory => {
            out.advice = Some("Continue Without Group Tracks to reuse finished steps and keep the group peaks. Each sample keeps its own track.".into());
            out.buttons.extend(step_log);
            out.resume = false;
        }
        K::Memory => {
            out.advice =
                Some("Use a server with more memory. Show the Step’s Log has details.".into());
            out.buttons.extend(step_log);
            out.resume = false;
        }
        K::Tools => {
            out.advice =
                Some("Check and repair sandhill-nextflow, then Continue Finding Peaks.".into());
            out.buttons.push(Button::Repair);
            out.resume = true;
        }
        K::Containers => {
            out = words::failure(f, state, &page.device, page.container);
            out.advice = Some(
                "Show Log has its words. The server’s administrator can tell what to change."
                    .into(),
            );
            out.buttons = step_log.into_iter().collect();
        }
        K::CountFailed => {
            out.top = Some((
                "nf-core/cutandrun ended. Counting the fragments in its peaks stopped.".into(),
                None,
            ));
            out.buttons.extend(step_log);
            out.resume = true;
        }
        K::Disk | K::Network | K::Restarted | K::Reference => {
            out = words::failure(f, state, &page.device, page.container);
        }
        K::LowMapping | K::StepFailed | K::Other => {
            if f.sample.is_some() && state.samples.len() > 1 {
                out.buttons.push(Button::LeaveOut);
            }
            out.buttons.extend(step_log);
            if f.actions.contains(&PipelineAction::TryAgain) {
                out.buttons.push(Button::TryAgain);
            }
        }
    }
    out.top = out
        .top
        .map(|(text, detail)| (resume_words(&text), detail.map(|d| resume_words(&d))));
    if f.kind == K::Reference {
        // Older saved failures still use the counting verb. Leave the
        // source folder and filenames as they were recorded.
        if let Some(advice) = &mut out.advice
            && let Some(prefix) = advice.strip_suffix("Continue Counting.")
        {
            *advice = format!("{prefix}{CONTINUE}.");
        }
    } else {
        out.advice = out.advice.map(|advice| resume_words(&advice));
    }
    out
}

pub(super) fn handover(
    page: &PipelinePage,
    state: &PipelineRunState,
    a: &PipelineActions,
    mut body: View,
) -> View {
    let p = gp();
    let mut good = state
        .samples
        .iter()
        .filter(|s| s.stage == PipelineSampleStage::Done && !is_control(s))
        .filter_map(|s| Some((s.name.as_str(), s.atac.as_ref()?.peaks?)))
        .collect::<Vec<_>>();
    good.sort_by_key(|sample| sample.1);
    // ChIP-seq: the samples apart from their controls, and the antibody
    // the merged peaks are of.
    let ((samples_done, samples_all), controls) = counted(state);
    let cut = page.cut();
    let chip = controls.is_some() || cut;
    let (n, total) = if chip {
        (samples_done, samples_all)
    } else {
        (state.completed_samples, state.samples.len())
    };
    let antibody = state
        .samples
        .iter()
        .find_map(|s| s.atac.as_ref()?.sample.assignment.antibody.clone())
        .unwrap_or_default();
    let elapsed = time(state.elapsed_seconds);
    let outputs = state.atac.as_ref().and_then(|atac| atac.outputs.as_ref());
    let one = n == 1 && state.counts.is_none();
    let regions = outputs.map_or(0, |o| o.region_count) as u64;
    if one {
        let sentence = good.first().map_or_else(
            || format!("Found peaks in one sample in {elapsed}."),
            |(name, peaks)| {
                format!(
                    "Found peaks in {name} in {elapsed}: {} peaks.",
                    count(*peaks)
                )
            },
        );
        body = body
            .child(top(sentence, None))
            .child(mark_line(GuidedOutcome::Warning, ONE_SAMPLE, true))
            .child(
                row().child(
                    small_button("Start an Analysis…", Kind::Plain, true, act(&a.start_again))
                        .test_id("atac-start-again"),
                ),
            );
    } else {
        // CUT&RUN's Input DNA, with MACS2 (Q1229).
        let input = sandhill_proto::CutCaller::of(
            state
                .samples
                .iter()
                .filter_map(|s| s.atac.as_ref())
                .map(|a| &a.sample.assignment),
        ) == Some(sandhill_proto::CutCaller::Macs2);
        let against = match (cut, controls.is_some()) {
            (true, true) if input => " against their Input DNA",
            (true, true) => " against their IgG",
            (true, false) => " without IgG",
            (false, true) => " against their controls",
            (false, false) => "",
        };
        let peaks = match (good.first(), good.last()) {
            (Some((_, low)), Some((_, high))) if low != high => {
                format!(
                    "{} to {} peaks each{against}, and ",
                    count(*low),
                    count(*high)
                )
            }
            (Some((_, value)), _) => format!("{} peaks each{against}, and ", count(*value)),
            _ => String::new(),
        };
        let where_counted = if state.left_out.is_empty() && n == total {
            "counted in every sample."
        } else {
            "counted in the samples kept."
        };
        let built = state.setup.iter().any(|line| {
            line.step == PipelineSetupStep::BuildingBowtie2Index
                && line.state == sandhill_proto::PipelineStepState::Done
        });
        let sentence = if cut {
            let peaks = peaks.trim_end_matches(", and ");
            format!(
                "Found peaks in {n} of {total} samples in {elapsed}{}: {peaks}, and {} merged {antibody} peaks. Sandhill counted the fragments in them in {}.",
                if built {
                    ", the Bowtie2 index included"
                } else {
                    ""
                },
                count(regions),
                if state.left_out.is_empty() && n == total {
                    "every sample"
                } else {
                    "the samples kept"
                }
            )
        } else if chip {
            format!(
                "Found peaks in {n} of {total} samples in {elapsed}: {peaks}{} merged {antibody} peaks, {where_counted}",
                count(regions)
            )
        } else {
            format!(
                "Found peaks in {n} of {total} samples in {elapsed}: {peaks}{} consensus regions, {where_counted}",
                count(regions)
            )
        };
        let tiles = match controls {
            Some((_, c)) => row()
                .gap(px(crate::look::GAP_6))
                .child(text_tile("Samples", n.to_string(), p.text))
                .child(text_tile("Controls", c.to_string(), p.text))
                .child(text_tile("Peaks", count(regions), p.text))
                .child(text_tile("Time", elapsed, p.text)),
            None => row()
                .gap(px(crate::look::GAP_6))
                .child(text_tile("Samples", n.to_string(), p.text))
                .child(text_tile("Regions", count(regions), p.text))
                .child(text_tile("Time", elapsed, p.text)),
        };
        let mut results = column()
            .child(t(sentence).test_id("pipeline-done-sentence"))
            .child(tiles);
        if state.counts.is_some() {
            results = results.child(result_table(
                if chip { "Peak counts" } else { "Region counts" },
                small_button("Open Table", Kind::Plain, true, act(&a.table))
                    .test_id("atac-open-counts"),
            ));
        }
        let mut notes = column().max_w(px(super::super::view::READS_NOTE_WIDTH));
        if state.counts.is_some() {
            notes = notes.child(ok_line(if cut {
                CUT_COUNTS_NOTE
            } else if chip {
                CHIP_COUNTS_NOTE
            } else {
                COUNTS_NOTE
            }));
        }
        if cut && state.counts.is_some() {
            notes = notes.child(ok_line(SUMMIT_NOTE));
        }
        // Nothing was built when the run had no BWA index to build.
        let kept_before = !state
            .setup
            .iter()
            .any(|line| line.step == PipelineSetupStep::BuildingBwaIndex);
        if cut && let Some(index) = state.atac.as_ref().and_then(|a| a.bwa_index.as_ref()) {
            let folder =
                crate::quick::guided::reads::words::parent_folder(index.trim_end_matches("/index"));
            notes = notes.child(ok_line(
                match state.atac.as_ref().and_then(|a| a.bwa_build_seconds) {
                    Some(seconds) if built => format!(
                        "Bowtie2 index: built by this run in {} and kept in {folder}, for later CUT&RUN and CUT&Tag runs.",
                        time(seconds)
                    ),
                    _ => format!("Bowtie2 index: the one kept, in {folder}. Nothing was built."),
                },
            ));
        } else if chip
            && kept_before
            && let Some(index) = state.atac.as_ref().and_then(|a| a.bwa_index.as_ref())
        {
            // The shared index (Q1011): ATAC-seq's earlier name says who
            // built it.
            let who = if index.contains("atacseq") {
                "the one Bulk ATAC-seq built"
            } else {
                "the one kept"
            };
            notes = notes.child(ok_line(format!(
                "BWA index: {who}, kept in {}. Nothing was built.",
                crate::quick::guided::reads::words::parent_folder(index.trim_end_matches("/index"))
            )));
        } else if let Some(index) = state.atac.as_ref().and_then(|a| a.bwa_index.as_ref()) {
            let seconds = page
                .guide
                .plan
                .as_ref()
                .and_then(|plan| plan.atac.as_ref())
                .map_or(5_400, |atac| atac.bwa_index.build_seconds);
            notes = notes.child(ok_line(format!(
                "BWA index: kept in {}, so the next run on {} starts about {} sooner.",
                words::parent(index),
                page.device.label,
                build_time(seconds)
            )));
        }
        if state.counts.is_some() {
            notes = notes.child(ok_line(if chip { PEAKS_NOTE } else { REGIONS_NOTE }));
        }
        notes = notes.child(look_at_note(if cut { CUT_NEXT } else { NEXT }));
        body = beside_notes(page.wide, body, results, notes);
    }
    for missing in &state.missing_samples {
        let reason = state
            .failures
            .iter()
            .find(|f| f.sample.as_ref() == Some(missing));
        body = body.child(mark_line(
            GuidedOutcome::Warning,
            reason.map_or_else(
                || format!("{missing} is missing from the region counts."),
                |failure| curly(&failure.message),
            ),
            true,
        ));
    }
    for left in &state.left_out {
        body = body.child(muted(format!("{} · {}", left.sample, curly(&left.reason))));
    }
    body
}

pub(super) fn work_review(bytes: u64, chip: bool, cut: bool) -> String {
    // CUT&RUN's and CUT&Tag's, measured on phase 3's runs (2026-12-09):
    // about 13 times the reads and 16 GB more, the genome prepared in every
    // run (the daemon's room for it, `nf_core::CUTANDRUN`).
    if cut {
        return format!(
            "Nextflow’s working files, about 14 times the reads and 17 GB more: {} here. They stay until you delete them, so Continue Finding Peaks can reuse finished steps.",
            decimal_size(bytes.saturating_mul(14).saturating_add(17_000_000_000))
        );
    }
    // ChIP-seq's, measured on ENCODE's CTCF (2026-12-08): 9.6 times.
    let times = if chip { 10 } else { 5 };
    format!(
        "Nextflow’s working files, about {times} times the reads: {} here. They stay until you delete them, so Continue Finding Peaks can reuse finished steps.",
        decimal_size(bytes.saturating_mul(times))
    )
}

pub(super) fn run_number(number: Option<u64>, paired: bool) -> String {
    number
        .map(|n| {
            let value = reads_cell(n);
            if paired {
                value
            } else {
                format!("{value} reads")
            }
        })
        .unwrap_or_default()
}

pub(super) fn review_footer(plan: Option<&PipelinePlan>) -> &'static str {
    if plan.is_some_and(all_ready) {
        "Find the Peaks"
    } else {
        SETUP
    }
}
