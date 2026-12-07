//! The peak-finding review, progress and hand-over on the shared pipeline page.

use nsh_core::prelude::*;
use sandhill_proto::{
    AtacReview, GuidedOutcome, PipelineAction, PipelineBwaIndex, PipelineContainerKind,
    PipelineFailure, PipelineFailureKind, PipelinePlan, PipelineRunState, PipelineSampleStage,
    PipelineSetupLine, PipelineSetupStep, PipelineStage, PipelineStarIndexState, PipelineStepState,
};

use super::view::{PipelineActions, PipelinePage};
use super::words::{self, Button, Failed, Mark, RefLine, all_ready, curly, first_sentence};
use crate::quick::guided::count;
use crate::quick::guided::reads::{
    atac::ONE_SAMPLE,
    view::{act, mark_line, muted, ok_line, top},
    words::{Device, reads_cell, threshold},
};
use crate::quick::guided::view::{column, look_at_note, result_table, row, t, text_tile};
use crate::quick::single_cell::python::download::decimal_size;
use crate::quick::view::{gp, small_button};
use crate::units::duration;
use crate::welcome::widgets::Kind;

pub(super) const CONTINUE: &str = "Continue Finding Peaks";
pub(super) const WITHOUT_TRACKS: &str = "Continue Without Group Tracks";
pub(super) const SETUP: &str = "Set Up and Find Peaks";
pub(super) const COUNTS_NOTE: &str = "The region counts are featureCounts’ whole numbers, one column per sample in your names: the table Your samples opens.";
pub(super) const REGIONS_NOTE: &str = "Each region is named by its place, such as chr1:10001-10500, so the names stay the same if the pipeline runs again.";
pub(super) const NEXT: &str =
    "Read quality, the next step: how good each sample’s library is, by ENCODE’s marks.";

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

pub(super) fn index_time(index: &PipelineBwaIndex, device: &Device) -> String {
    match index.state {
        PipelineStarIndexState::BuiltByThisRun => format!(
            ", {} of it building the BWA index, once on {}",
            build_time(index.build_seconds),
            device.label
        ),
        PipelineStarIndexState::BuildingElsewhere => format!(
            ", once {} has built the BWA index",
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
    let first = if p.fetched && p.image_download_bytes == 0 && !docker {
        (
            true,
            format!(
                "{title} (commit {commit}), with nf-core’s defaults and narrow peaks: ready, with its tools’ images ({}).",
                decimal_size(p.image_bytes)
            ),
        )
    } else if p.fetched {
        (
            true,
            format!("{title} (commit {commit}), with nf-core’s defaults and narrow peaks: ready."),
        )
    } else {
        (
            false,
            format!(
                "{title} at commit {commit}, with nf-core’s defaults and narrow peaks: from GitHub with its plugin, kept in ~/.sandhill/nextflow."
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
        Some(format!(
            "The tools’ images, {} sealed bundles fetched by Nextflow the first time each tool runs: about {}{folder}.",
            p.images.iter().filter(|i| !i.ready).count(),
            decimal_size(p.image_download_bytes)
        ))
    } else {
        None
    };
    (first, images)
}

pub(super) fn reference_lines(
    device: &Device,
    plan: &PipelinePlan,
    atac: &AtacReview,
) -> Vec<RefLine> {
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
            RefLine::Ready(format!("BWA index: {kept}"))
        }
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
                "BWA index: being built by {who}{age}. This run waits for it, then uses it."
            ))
        }
    });
    let mut details = Vec::new();
    if let Some(size) = atac.macs_gsize {
        if let Some(length) = atac.read_length
            && reference.reference.origin.is_gencode()
        {
            details.push(format!(
                "Effective genome size: {}, deepTools’ value for {length}-base reads.",
                count(size)
            ));
        } else {
            details.push(format!("Effective genome size: {}.", count(size)));
        }
    }
    if let Some(chromosome) = &atac.mito_name {
        details.push(format!("Mitochondrial chromosome: {chromosome}."));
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
    let Some(seconds) = atac.bwa_build_seconds else {
        return Some(format!("{title}: BWA index kept for later runs."));
    };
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
    match state.stage {
        PipelineStage::InstallingNextflow => Some("making sandhill-nextflow"),
        PipelineStage::DownloadingGenome => Some("the reference"),
        PipelineStage::WaitingForBwaIndex => Some("waiting for the BWA index"),
        _ => match (active(S::GettingImages), active(S::BuildingBwaIndex)) {
            (true, true) => Some("the tools’ images and the BWA index"),
            (true, false) => Some("the tools’ images"),
            (false, true) => Some("the BWA index"),
            _ if active(S::FetchingPipeline) || state.stage == PipelineStage::Starting => {
                Some("the pipeline")
            }
            _ => None,
        },
    }
}

pub(super) fn top_line(state: &PipelineRunState, continued: bool) -> String {
    let n = state.samples.len();
    let done = state.completed_samples;
    let total = format!("{done} of {n} samples done");
    let mut parts = Vec::new();
    if let Some(setup) = setting_up(state) {
        parts.push(format!("Setting up: {setup}"));
    }
    parts.push(total);
    if done == n && n > 0 {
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
        format!(
            "Finding peaks: {} of {} samples done",
            state.completed_samples,
            state.samples.len()
        )
    }
}

pub(crate) fn rail_line(state: &PipelineRunState) -> Option<String> {
    let kept = state.samples.len();
    let found = state.completed_samples;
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
        (K::NoPeaks, Some(sample)) => format!("No open places were found in {sample}."),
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
        K::TooFewReads | K::NoPeaks | K::DamagedFastq => {
            if state.samples.len() > 1 && f.sample.is_some() {
                out.buttons.push(Button::LeaveOut);
            }
            if f.kind == K::NoPeaks {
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
        .filter(|s| s.stage == PipelineSampleStage::Done)
        .filter_map(|s| Some((s.name.as_str(), s.atac.as_ref()?.peaks?)))
        .collect::<Vec<_>>();
    good.sort_by_key(|sample| sample.1);
    let n = state.completed_samples;
    let total = state.samples.len();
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
        let peaks = match (good.first(), good.last()) {
            (Some((_, low)), Some((_, high))) if low != high => {
                format!("{} to {} peaks each, and ", count(*low), count(*high))
            }
            (Some((_, value)), _) => format!("{} peaks each, and ", count(*value)),
            _ => String::new(),
        };
        let where_counted = if state.left_out.is_empty() && n == total {
            "counted in every sample."
        } else {
            "counted in the samples kept."
        };
        let sentence = format!(
            "Found peaks in {n} of {total} samples in {elapsed}: {peaks}{} consensus regions, {where_counted}",
            count(regions)
        );
        let mut results = column()
            .child(t(sentence).test_id("pipeline-done-sentence"))
            .child(
                row()
                    .gap(px(crate::look::GAP_6))
                    .child(text_tile("Samples", n.to_string(), p.text))
                    .child(text_tile("Regions", count(regions), p.text))
                    .child(text_tile("Time", elapsed, p.text)),
            );
        if state.counts.is_some() {
            results = results.child(result_table(
                "Region counts",
                small_button("Open Table", Kind::Plain, true, act(&a.table))
                    .test_id("atac-open-counts"),
            ));
        }
        let mut notes = column();
        if state.counts.is_some() {
            notes = notes.child(ok_line(COUNTS_NOTE));
        }
        if let Some(index) = state.atac.as_ref().and_then(|a| a.bwa_index.as_ref()) {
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
            notes = notes.child(ok_line(REGIONS_NOTE));
        }
        notes = notes.child(look_at_note(NEXT));
        body = if page.wide {
            body.child(
                view()
                    .flex_row()
                    .w_full()
                    .items_start()
                    .gap(px(crate::look::GAP_12))
                    .child(results.flex_1().min_w(px(0.0)))
                    .child(notes.flex_shrink_0().w(percentage(0.4))),
            )
        } else {
            body.child(results).child(notes)
        };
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

pub(super) fn work_review(bytes: u64) -> String {
    format!(
        "Nextflow’s working files, about 5 times the reads: {} here. They stay until you delete them, so Continue Finding Peaks can reuse finished steps.",
        decimal_size(bytes.saturating_mul(5))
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
