//! The full pipeline's pages and footers, drawn from plain values (the
//! drawings' screens 1 to 5 in `docs/design/ui/fastq-nfcore/screens-page.html`)
//! with phase 1's own pieces, so they sit beside the quick count's pages
//! without a seam. What each button does comes from the caller, so every
//! state is drawn in the tests without a window.

use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_proto::{
    GuidedOutcome, PipelineContainerKind, PipelineDeleteKind, PipelineFailureKind,
    PipelineRunState, PipelineSampleProgress, PipelineSampleStage, PipelineStage,
    PipelineStepState, PipelineStudyStep, ReadsReferenceUsed, ReadsToolsState,
};

use super::words::{self, Button, Mark, RefLine};
use super::{Asking, PipelineGuide, Way, atac};
use crate::icons::{icon, picture};
use crate::look::{self, columns::cut_text};
use crate::quick::guided::reads::reference_send::{
    CONTINUE_COUNTING, Card, TransferAction, transfer_view,
};
use crate::quick::guided::reads::view::{
    Act, act, cell, cell_text, footer_bar, mark_line, muted, numeric_cell, numeric_column_width,
    ok_line, review_box, scrolling_table, stop_row, table_box, table_row, title, top,
};
use crate::quick::guided::reads::words::Device;
use crate::quick::guided::view::{
    GUIDE_CARD_WIDTH, beside_notes, bold, column, look_at_note, prose, result_table, row, t,
    text_tile,
};
use crate::quick::single_cell::python::download::decimal_size;
use crate::quick::view::{GUIDE_NUMBER_FIELD, field, gp, line, pill, small_button, stop_button};
use crate::units::duration;
use crate::welcome::widgets::{self, Kind};

/// What the full pipeline's page shows.
pub struct PipelinePage<'a> {
    pub device: Device<'a>,
    /// The organism as sentences name it: "human".
    pub organism: String,
    /// The samples ticked in Your reads.
    pub samples: usize,
    pub input_bytes: u64,
    pub groups_ready: bool,
    pub guide: &'a PipelineGuide,
    /// The record holds the pipeline's counts.
    pub finished: bool,
    /// Change…'s Cores to use, as typed.
    pub cores: Signal<String>,
    /// How many genes the count table has, once read.
    pub genes: Option<u64>,
    /// Results beside their notes.
    pub wide: bool,
    /// Both counts: the pills, with the line beside them.
    pub pills: Option<Option<String>>,
    /// The way back to the quick count shows (one way, before it starts).
    pub way_line: bool,
    /// A second count beside a quick count in use.
    pub second: bool,
    /// Now, in Unix seconds, for how long a delete has run.
    pub now: u64,
    /// The library types' line, from Read quality's measurements.
    pub library: Option<(bool, String)>,
    /// The release, "nf-core/rnaseq" and "3.28.0".
    pub release: (String, String),
    /// The reference the run aligns to, once known.
    pub reference: Option<ReadsReferenceUsed>,
    /// The container system the run uses, for its failure's words.
    pub container: Option<PipelineContainerKind>,
    /// This run built the STAR index and Sandhill kept it.
    pub star_built_here: bool,
    /// ChIP-seq: what the antibody is against, for sharp or wide peaks.
    pub chip: Option<sandhill_proto::ChipTarget>,
}

impl PipelinePage<'_> {
    /// The run hands over peaks (nf-core/atacseq or nf-core/chipseq): the
    /// runner's record of the pipeline decides, by its name.
    pub(super) fn is_atac(&self) -> bool {
        sandhill_proto::PipelineName::from_nf_core(&self.release.0).is_some_and(|p| p.peaks())
    }

    /// nf-core/chipseq: ChIP-seq's words where they differ.
    pub(super) fn chip(&self) -> bool {
        sandhill_proto::PipelineName::from_nf_core(&self.release.0)
            == Some(sandhill_proto::PipelineName::Chipseq)
    }

    /// CUT&RUN or CUT&Tag: nf-core/cutandrun.
    pub(super) fn cut(&self) -> bool {
        sandhill_proto::PipelineName::from_nf_core(&self.release.0)
            == Some(sandhill_proto::PipelineName::Cutandrun)
    }
}

/// What the full pipeline's buttons do.
#[derive(Clone)]
pub struct PipelineActions {
    /// Use the Quick Count, Use the Full Pipeline…, and the pills.
    pub way: Rc<dyn Fn(Way)>,
    /// The footer's Set Up and Count: opens the review.
    pub review: Act,
    pub cancel_review: Act,
    /// The review's verb.
    pub start: Act,
    pub files: Act,
    pub allow: Rc<dyn Fn(bool)>,
    /// Change… or Hide Choices.
    pub change: Act,
    pub apply: Act,
    /// Change… where the work folder goes.
    pub work_folder: Act,
    /// Change… the reference folder.
    pub reference_folder: Act,
    pub space: Act,
    pub stop_ask: Act,
    pub stop_cancel: Act,
    pub stop: Act,
    /// Continue Counting, and Try Again.
    pub resume: Act,
    pub resume_without_tracks: Act,
    /// Continue with 200 Bases, for the sample MACS3 couldn't measure.
    pub resume_with_fragment: Rc<dyn Fn(String)>,
    /// Find the Peaks Again by Sample Size (CUT&RUN and CUT&Tag).
    pub by_sample_size: Act,
    /// Choose Another Control…: back to Your reads.
    pub choose_control: Act,
    pub start_again: Act,
    pub log: Act,
    /// Show the Step's Log, with the log's path.
    pub step_log: Rc<dyn Fn(String)>,
    /// The metro map's popup and tab (`docs/design/metro-map-plan.md`,
    /// phase 2): none where there is no workbench.
    pub(crate) map: Option<crate::quick::guided::reads::metro::MapActs>,
    /// Delete the Alignments… or Delete the Work Folder…: asks in the row.
    pub ask_delete: Rc<dyn Fn(PipelineDeleteKind)>,
    /// Cancel in a row's question.
    pub cancel_ask: Act,
    /// The red Delete in the row.
    pub delete: Act,
    /// Leave Out a Sample…: picks the sample, then asks in the row.
    pub pick_leave_out: Act,
    pub leave_out: Act,
    pub repair: Act,
    pub organism: Act,
    pub next: Act,
    pub table: Act,
    /// The reference card's buttons, Download on This Mac and Send's
    /// Open among them.
    pub(crate) transfer: Rc<dyn Fn(TransferAction)>,
}

/// Where the run is, for the page and the footer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Not started: what will happen, Change…, the review.
    Before,
    Running,
    /// Stopped or failed before the counts were handed over.
    Stopped,
    /// The counts are handed over.
    Done,
}

/// CUT&RUN and CUT&Tag whose controls are Input DNA, whose peaks MACS2
/// finds (Q1229): from the run, else its plan.
fn input_dna(page: &PipelinePage) -> bool {
    use sandhill_proto::CutCaller;
    let state = page.guide.state.as_ref().map(|state| {
        CutCaller::of(
            state
                .samples
                .iter()
                .filter_map(|s| s.atac.as_ref())
                .map(|a| &a.sample.assignment),
        )
    });
    let plan = page
        .guide
        .plan
        .as_ref()
        .and_then(|plan| plan.atac.as_ref())
        .map(|atac| CutCaller::of(atac.samples.iter().map(|s| &s.assignment)));
    state.or(plan).flatten() == Some(CutCaller::Macs2)
}

pub fn phase(page: &PipelinePage) -> Phase {
    let Some(state) = &page.guide.state else {
        return if page.finished {
            Phase::Done
        } else {
            Phase::Before
        };
    };
    if words::running(state.stage) {
        Phase::Running
    } else if state.counts.is_some()
        || page.finished
        || page.is_atac() && state.stage == PipelineStage::Done
    {
        Phase::Done
    } else if !words::started(state) {
        Phase::Before
    } else {
        Phase::Stopped
    }
}

/// A quiet line with its button at the right: the way lines, the work
/// folder after a stop.
pub(crate) fn line_button(text_: String, button: View) -> View {
    let p = gp();
    view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_8))
        .max_w(px(GUIDE_CARD_WIDTH))
        .child(view().flex_1().min_w(px(0.0)).child(line(text_, p.muted)))
        .child(button)
}

/// The Counts pills of an analysis with both counts, and the line beside
/// them.
pub(crate) fn pills(picked: Way, note: Option<String>, choose: &Rc<dyn Fn(Way)>) -> View {
    let p = gp();
    let pick = |way: Way, label: &str, id: &str| {
        let choose = choose.clone();
        pill(label, picked == way, move || choose(way)).test_id(id)
    };
    row()
        .test_id("counts-pills")
        .child(t("Counts"))
        .child(
            view()
                .flex_row()
                .gap(px(look::GAP_2))
                .child(pick(Way::Quick, "Quick count", "counts-pill-quick"))
                .child(pick(Way::Pipeline, "Full pipeline", "counts-pill-pipeline")),
        )
        .children(note.map(|n| line(n, p.muted)))
}

fn section(s: &str) -> View {
    let p = gp();
    view().child(
        text(s.to_string())
            .text_size(move || px(look::small()))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(p.muted)
            .pt(px(look::GAP_4)),
    )
}

fn wide_text(s: impl Into<String>) -> View {
    view().child(t(s).max_w(|| px(look::reading_measure())))
}

/// The running mark in a line's mark slot (Juanjose, 2026-12-07: the
/// spinner replaced the still busy dot; still since 2026-12-13, Q1292).
pub(crate) fn busy_line(s: impl Into<String>) -> View {
    view()
        .flex_row()
        .items_start()
        .w_full()
        .gap(px(look::GAP_4))
        .max_w(|| px(look::reading_measure()))
        .child(
            view()
                .w(move || px(look::icon_small()))
                .flex_none()
                .items_center()
                .pt(px(look::GAP_2))
                .child(look::motion::spinner(look::icon_small)),
        )
        .child(t(s).flex_1().min_w(px(0.0)))
}

/// A line still to come, its mark slot empty.
fn waiting_line(s: impl Into<String>) -> View {
    let p = gp();
    view()
        .flex_row()
        .items_start()
        .w_full()
        .gap(px(look::GAP_4))
        .max_w(|| px(look::reading_measure()))
        .child(view().w(move || px(look::icon_small())).flex_none())
        .child(line(s.into(), p.muted).flex_1().min_w(px(0.0)))
}

fn error_line(s: impl Into<String>) -> View {
    view().child(line(s.into(), gp().err).max_w(|| px(look::reading_measure())))
}

/// CUT&RUN's and CUT&Tag's "What this step makes" (drawn as `review`,
/// approved on 2026-12-09): the antibody, whether any sample has an IgG,
/// and whether E. coli DNA scales the tracks.
struct CutMakes {
    antibody: String,
    igg: bool,
    spike: bool,
    /// Input DNA for controls: MACS2's peaks (Q1229), narrow or broad.
    input: Option<bool>,
}

fn cut_makes(page: &PipelinePage) -> Option<CutMakes> {
    let atac = page.guide.plan.as_ref()?.atac.as_ref()?;
    let chip = atac.chip.as_ref().filter(|chip| chip.method.is_cut())?;
    Some(CutMakes {
        antibody: chip.antibody.clone(),
        igg: atac.samples.iter().any(|s| s.assignment.is_control()),
        spike: chip.spike_in == sandhill_proto::ChipSpikeIn::EColi,
        input: (sandhill_proto::CutCaller::of(atac.samples.iter().map(|s| &s.assignment))
            == Some(sandhill_proto::CutCaller::Macs2))
        .then(|| chip.target.narrow()),
    })
}

/// "What this step makes", as the quick count says it.
fn makes(is_atac: bool, chip: Option<sandhill_proto::ChipTarget>, cut: Option<CutMakes>) -> View {
    let p = gp();
    let item = |name: &str, detail: &str| {
        view()
            .flex_row()
            .gap(px(look::GAP_6))
            .child(view().w(px(look::icon_small())).flex_none())
            .child(
                view()
                    .flex_1()
                    .min_w(px(0.0))
                    .max_w(|| px(look::reading_measure()))
                    .child(bold(name.to_string()))
                    .child(line(detail.to_string(), p.muted)),
            )
    };
    let base = view()
        .gap(px(look::GAP_8))
        .mt(px(look::GAP_6))
        .test_id("pipeline-makes")
        .child(
            text("What this step makes")
                .text_size(move || px(look::label()))
                .font_weight(FontWeight::SEMIBOLD),
        )
        .child(bold("Tables"));
    if let Some(cut) = cut {
        let against = if cut.igg {
            "found against its IgG"
        } else {
            "its strongest 5% of regions, as nf-core does without IgG"
        };
        let scaled = if cut.spike {
            "scaled by its reads from E. coli DNA"
        } else {
            "scaled to 1 million fragments"
        };
        base.child(item("Peak counts", "One row per merged peak, named by its place (chr1:10001-10500), and a column of whole numbers per sample, counted by Sandhill once nf-core has ended; controls have none. The table Your samples will open."))
            .child(item("Library sizes", "Each sample’s usable fragments, used to normalise."))
            .child(bold("Files"))
            .child(item("Peaks", &match cut.input {
                Some(narrow) => format!(
                    "Each sample’s {} peaks from MACS2, found against its Input DNA, and {}’s merged peaks; the middle of each merged peak’s best-scoring peak stands in for its summit.",
                    if narrow { "narrow" } else { "broad" },
                    cut.antibody
                ),
                None => format!("Each sample’s peaks from SEACR, {against}, and {}’s merged peaks. SEACR gives no summit: the middle of each peak’s strongest stretch stands in.", cut.antibody),
            }))
            .child(item("Tracks", &format!("Coverage per sample and per control, {scaled}, for the Signal tab.")))
            .child(item("Alignments", "A filtered BAM file per sample and per control, with its index. Sandhill counts the fragments in the peaks from them."))
            .child(item("Reports", "nf-core’s MultiQC page."))
    } else if let Some(target) = chip {
        let peaks = if target.narrow() { "sharp" } else { "wide" };
        base.child(item("Peak counts", "One row per merged peak, named by its place (chr1:10001-10500), and a column of whole numbers per sample; controls have none. The table Your samples will open."))
            .child(item("Library sizes", "Each sample’s usable reads, used to normalise."))
            .child(bold("Files"))
            .child(item("Peaks", &format!("Each sample’s {peaks} peaks, found against its control, with their summits; and the antibody’s merged peaks.")))
            .child(item("Tracks", "Coverage per sample and per control, scaled to 1 million mapped reads, for the Signal tab."))
            .child(item("Alignments", "A filtered BAM file per sample and per control, with its index."))
            .child(item("Reports", "nf-core’s MultiQC page."))
    } else if is_atac {
        base.child(item("Region counts", "One row per consensus region, named by its place (chr1:10001-10500), and a column of whole numbers per sample: the table Your samples opens."))
            .child(item("Library sizes", "Each sample’s usable fragments, used to normalise."))
            .child(bold("Files"))
            .child(item("Peaks", "Each sample’s and each group’s narrow peaks, with their summits."))
            .child(item("Tracks", "Coverage per sample and per group, scaled to 1 million mapped reads, for a genome browser."))
            .child(item("Alignments", "A filtered BAM file per sample and per group, with its index."))
            .child(item("Reports", "nf-core’s MultiQC page and ataqv’s ATAC-seq report."))
    } else {
        base.child(item("Gene counts", words::GENE_COUNTS))
            .child(bold("Files"))
            .child(item("Alignments", words::ALIGNMENTS_MADE))
            .child(item("MultiQC report", words::MULTIQC_MADE))
    }
}

/// What will happen, in up to three lines with their icons.
fn will_happen(page: &PipelinePage) -> View {
    let p = gp();
    let mut list = view()
        .gap(px(look::GAP_4))
        .max_w(|| px(look::reading_measure()))
        .test_id("pipeline-will-happen");
    match (&page.guide.plan, &page.guide.plan_error) {
        (Some(plan), _) => {
            for (name, text_) in words::will_happen(&page.device, plan, page.samples) {
                list = list.child(
                    view()
                        .flex_row()
                        .items_start()
                        .gap(px(look::GAP_6))
                        .child(
                            view()
                                .mt(px(1.0))
                                .child(icon(name, look::icon_small, p.muted)),
                        )
                        .child(t(text_).flex_1().min_w(px(0.0))),
                );
            }
        }
        (None, Some(err)) => list = list.child(line(err.clone(), p.err)),
        (None, None) => {
            let message = if page.is_atac() && !page.groups_ready {
                crate::quick::guided::reads::atac::CONFIRM_FIRST
            } else if page.is_atac() {
                "Reading what Find the peaks needs on this server…"
            } else {
                "Reading what the full pipeline needs on this server…"
            };
            list = list.child(line(message, p.muted));
        }
    }
    list
}

/// Change…'s form: Cores to use, Where the work folder goes.
fn choices(page: &PipelinePage, a: &PipelineActions) -> Option<View> {
    let p = gp();
    if !page.guide.choices {
        return None;
    }
    let plan = page.guide.plan.as_ref();
    let cores = plan
        .map(|plan| words::cores_line(&page.device, plan))
        .unwrap_or_default();
    let folder = plan.map(|p| p.work_folder.clone()).unwrap_or_default();
    let free = plan
        .and_then(words::work_folder_free)
        .or(page.guide.work_folders.as_ref().and_then(|w| w.free_bytes))
        .map(|b| format!(" · {} free", decimal_size(b)))
        .unwrap_or_default();
    Some(
        view()
            .gap(px(look::GAP_6))
            .test_id("pipeline-choices")
            .child(
                row()
                    .child(t("Cores to use"))
                    .child(
                        field(page.cores, "")
                            .w(px(GUIDE_NUMBER_FIELD))
                            .label("Cores to use".to_string())
                            .test_id("pipeline-cores"),
                    )
                    .child(line(cores, p.muted)),
            )
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(look::GAP_8))
                    .max_w(px(GUIDE_CARD_WIDTH))
                    .child(t("Where the work folder goes").flex_none())
                    .child(
                        t(folder)
                            .number_of_lines(1)
                            .text_overflow(nsh_core::EllipsizeMode::Middle)
                            .min_w(px(0.0))
                            .flex_shrink(1.0),
                    )
                    .child(line(free, p.muted).flex_none())
                    .child(
                        small_button("Change…", Kind::Plain, true, act(&a.work_folder))
                            .test_id("pipeline-work-folder-change"),
                    ),
            )
            .child(muted(words::work_folder_note(&page.device)))
            .child(
                row()
                    .child(
                        small_button("Cancel", Kind::Plain, true, act(&a.change))
                            .test_id("pipeline-choices-cancel"),
                    )
                    .child(
                        small_button("Apply", Kind::Primary, true, act(&a.apply))
                            .test_id("pipeline-choices-apply"),
                    ),
            ),
    )
}

/// The review, opened in place above the footer.
fn review(page: &PipelinePage, a: &PipelineActions) -> Option<View> {
    let p = gp();
    let guide = page.guide;
    let plan = guide.plan.as_ref()?;
    if page.is_atac() && !page.groups_ready {
        return None;
    }
    let refusals = words::refusals(&page.device, plan);
    if !guide.reviewing && !(page.is_atac() && !refusals.is_empty()) {
        return None;
    }
    let mut lines: Vec<View> = vec![
        view().child(
            t(words::review_head(&page.device, plan, page.samples))
                .font_weight(FontWeight::MEDIUM)
                .max_w(|| px(look::reading_measure())),
        ),
        section(page.device.label),
    ];
    let mark = |ok: bool| {
        if ok {
            GuidedOutcome::Pass
        } else {
            GuidedOutcome::Fail
        }
    };
    for c in words::server_checks(plan) {
        lines.push(mark_line(mark(c.ok), c.text, false));
    }
    if page.is_atac()
        && let Some(warning) = atac::server_warning(&page.device, plan)
    {
        lines
            .push(mark_line(GuidedOutcome::Warning, warning, true).test_id("atac-server-estimate"));
    }
    let container = words::container_check(plan);
    lines.push(mark_line(mark(container.ok), container.text, false));
    if plan.scheduler.is_some() {
        lines.push(mark_line(
            GuidedOutcome::Warning,
            crate::quick::guided::reads::words::LOGIN_NODE,
            true,
        ));
        let allow = a.allow.clone();
        lines.push(
            view().pl(px(18.0)).child(
                widgets::checkbox(
                    guide.allow_login_node,
                    crate::quick::guided::reads::words::LOGIN_TICK,
                    move |on| allow(on),
                )
                .test_id("pipeline-login-node"),
            ),
        );
    }
    if !refusals.is_empty() {
        let wanted = |w: words::Way| refusals.iter().any(|r| r.way == w);
        let mut ways = view()
            .flex_row()
            .flex_wrap()
            .justify_end()
            .gap(px(look::GAP_8));
        if wanted(words::Way::Space) {
            ways = ways
                .child(
                    small_button("Free Up Space", Kind::Plain, true, act(&a.space))
                        .test_id("pipeline-free-space"),
                )
                .child(
                    small_button("Change…", Kind::Plain, true, act(&a.work_folder))
                        .test_id("pipeline-work-folder-change"),
                );
        }
        if wanted(words::Way::Folder) {
            ways = ways.child(
                small_button("Change…", Kind::Plain, true, act(&a.reference_folder))
                    .test_id("pipeline-reference-change"),
            );
        }
        if !page.is_atac() {
            let quick = a.way.clone();
            ways = ways.child(
                small_button(words::USE_QUICK, Kind::Plain, true, move || {
                    quick(Way::Quick)
                })
                .test_id("pipeline-use-quick"),
            );
        }
        let missing_containers = page.is_atac() && plan.containers.chosen.is_none();
        if missing_containers {
            let label = if guide.show_files {
                "Hide What Was Checked"
            } else {
                "Show What Was Checked"
            };
            ways = ways.child(
                small_button(label, Kind::Plain, true, act(&a.files))
                    .test_id("atac-container-check"),
            );
            lines.push(muted(format!("Ask {}’s administrator for Apptainer: it needs no administrator rights to run, and Sandhill installs no container system. Sandhill checks again each time you open this step.", page.device.label)));
            if guide.show_files {
                for kind in [
                    PipelineContainerKind::Apptainer,
                    PipelineContainerKind::Singularity,
                    PipelineContainerKind::Docker,
                    PipelineContainerKind::Podman,
                ] {
                    let found = plan.containers.found.iter().find(|c| c.kind == kind);
                    let detail = found.map_or_else(
                        || format!("{}: not found.", kind.name()),
                        |found| {
                            format!(
                                "{}: {}.{}",
                                kind.name(),
                                found.path,
                                found
                                    .note
                                    .as_ref()
                                    .map(|n| format!(" {}", words::curly(n)))
                                    .unwrap_or_default()
                            )
                        },
                    );
                    lines.push(muted(detail));
                }
            }
        } else {
            ways = ways.child(
                small_button("Cancel", Kind::Plain, true, act(&a.cancel_review))
                    .test_id("pipeline-review-cancel"),
            );
        }
        let mut b = review_box("pipeline-review");
        for l in lines {
            b = b.child(l);
        }
        for r in &refusals {
            if !missing_containers
                || !r
                    .text
                    .starts_with("Find the peaks needs a container system")
            {
                b = b.child(error_line(r.text.clone()));
            }
        }
        return Some(b.child(ways));
    }
    lines.push(section("Nextflow"));
    if plan.tools.state == ReadsToolsState::Ready {
        lines.push(ok_line(words::tools_line(plan)));
    } else {
        lines.push(wide_text(words::tools_line(plan)));
        let mut packages = view().pl(px(look::GAP_12)).gap(px(look::GAP_2));
        for package in &plan.tools.packages {
            packages = packages.child(
                view()
                    .child(t(format!(
                        "{} {}",
                        package.name,
                        package.version.as_deref().unwrap_or("")
                    )))
                    .child(line(package.source.clone(), p.muted)),
            );
        }
        lines.push(packages.child(line("and the rest of Sandhill’s tested list", p.muted)));
    }
    lines.push(section("Pipeline"));
    let ((ready, first), images) = words::pipeline_lines(plan);
    lines.push(if ready {
        ok_line(first)
    } else {
        wide_text(first)
    });
    if let Some(images) = images {
        lines.push(muted(images));
    }
    if let Some(atac) = plan.atac.as_ref()
        && let Some(chip) = atac.chip.as_ref().filter(|chip| chip.method.is_cut())
    {
        // CUT&RUN and CUT&Tag (drawn as `review` and `review-spike`,
        // approved on 2026-12-09).
        lines.push(section("Samples and controls"));
        let what = match chip.target {
            sandhill_proto::ChipTarget::Factor => "a transcription factor",
            sandhill_proto::ChipTarget::SharpMark => "a sharp histone mark",
            sandhill_proto::ChipTarget::BroadMark => "a wide histone mark",
        };
        let spike = chip.spike_in == sandhill_proto::ChipSpikeIn::EColi;
        let with_igg = atac.samples.iter().any(|s| s.assignment.is_control());
        let pairs: Vec<String> = atac
            .samples
            .iter()
            .filter(|s| !s.assignment.is_control())
            .map(|s| match &s.assignment.control {
                Some(control) => format!("{} against {control}", s.assignment.sample),
                None => s.assignment.sample.clone(),
            })
            .collect();
        let macs2 = sandhill_proto::CutCaller::of(atac.samples.iter().map(|s| &s.assignment))
            == Some(sandhill_proto::CutCaller::Macs2);
        if macs2 {
            // Input DNA (Q1229, Q1235, as drawn): MACS2's peaks as ChIP-seq's.
            let (shape, cutoff) = if chip.target.narrow() {
                ("narrow", "q below 0.01")
            } else {
                ("broad", "broad cutoff 0.1")
            };
            lines.push(wide_text(format!(
                "{}, {what}. MACS2 finds each sample’s {shape} peaks against its Input DNA, {cutoff}, nf-core’s default:",
                chip.antibody
            )));
            lines.push(muted(format!("{}.", pairs.join(" · "))).test_id("chip-review-pairs"));
            lines.push(muted(if chip.target.narrow() {
                "A broad histone mark gets broad peaks instead (broad cutoff 0.1), as the ChIP-seq Guide does."
            } else {
                "A transcription factor or a sharp mark gets narrow peaks instead (q below 0.01), as the ChIP-seq Guide does."
            }));
        } else if with_igg {
            lines.push(wide_text(format!(
                "{}, {what}. SEACR finds each sample’s peaks against its IgG, with nf-core’s stringent setting:",
                chip.antibody
            )));
            lines.push(muted(format!("{}.", pairs.join(" · "))).test_id("chip-review-pairs"));
            if !spike {
                lines.push(muted("SEACR compares each sample with half its IgG’s signal, nf-core’s default when samples are scaled by their own size."));
            }
        } else {
            lines.push(wide_text(format!(
                "{}, {what}. No IgG: SEACR keeps each sample’s strongest 5% of regions as its peaks, nf-core’s rule without one:",
                chip.antibody
            )));
            lines.push(muted(format!("{}.", pairs.join(" · "))).test_id("chip-review-pairs"));
        }
        if spike {
            lines.push(section("Spike-in"));
            lines.push(wide_text("E. coli DNA, named in Your reads: each sample and control is scaled by its reads from the E. coli genome, nf-core’s default, so a change across the whole genome shows."));
            let ready = atac
                .reference_files
                .iter()
                .find(|f| f.label == "Spike-in genome")
                .is_some_and(|f| f.ready);
            lines.push(if ready {
                ok_line("E. coli K-12 MG1655’s genome, NCBI’s RefSeq GCF_000005845.2: fetched and checked. nf-core makes its small Bowtie2 index in each run, in under a minute.")
            } else {
                wide_text("E. coli K-12 MG1655’s genome, NCBI’s RefSeq GCF_000005845.2 (4.6 million bases): fetched once, 1.4 MB, and checked against the checksum Sandhill ships; nf-core makes its small Bowtie2 index in each run, in under a minute.")
            });
            lines.push(muted("Its reads are only counted: nothing about E. coli is analysed, or shown beyond a number for each sample."));
        } else {
            lines.push(section("Scaling"));
            lines.push(wide_text("No spike-in was named in Your reads: each sample and control is scaled by its own size, per million fragments. Nothing about E. coli is fetched."));
        }
    } else if let Some(atac) = plan.atac.as_ref()
        && let Some(chip) = &atac.chip
    {
        lines.push(section("Samples and controls"));
        let what = match chip.target {
            sandhill_proto::ChipTarget::Factor => "a transcription factor",
            sandhill_proto::ChipTarget::SharpMark => "a sharp histone mark",
            sandhill_proto::ChipTarget::BroadMark => "a wide histone mark",
        };
        let macs = if chip.target.narrow() {
            "sharp peaks, MACS3’s narrow peaks"
        } else if atac.replicated_peaks() {
            "wide peaks, MACS3’s broad peaks at ENCODE’s looser cut-off, p below 0.01, keeping the peaks two replicates of a group share"
        } else {
            "wide peaks, MACS3’s broad peaks at ENCODE’s looser cut-off, p below 0.01"
        };
        lines.push(wide_text(format!(
            "{}, {what}: {macs}. Each sample’s peaks are found against its control:",
            chip.antibody
        )));
        let pairs: Vec<String> = atac
            .samples
            .iter()
            .filter(|s| !s.assignment.is_control())
            .map(|s| match &s.assignment.control {
                Some(control) => format!("{} against {control}", s.assignment.sample),
                None => s.assignment.sample.clone(),
            })
            .collect();
        lines.push(muted(format!("{}.", pairs.join(" · "))).test_id("chip-review-pairs"));
    }
    lines.push(section("Reference"));
    for l in words::reference_lines(&page.device, plan) {
        lines.push(match l {
            RefLine::Ready(s) => ok_line(s),
            RefLine::Plain(s) => wide_text(s),
            RefLine::Busy(s) => busy_line(s),
            RefLine::Folder { folder, free } => view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_8))
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .flex_1()
                        .min_w(px(0.0))
                        .child(line("Folder: ", p.muted))
                        .child(t(folder))
                        .child(line(
                            free.map(|b| format!(" · {} free", decimal_size(b)))
                                .unwrap_or_default(),
                            p.muted,
                        )),
                )
                .child(
                    small_button("Change…", Kind::Plain, true, act(&a.reference_folder))
                        .test_id("pipeline-reference-change"),
                ),
        });
    }
    lines.push(section("Work folder"));
    lines.push(
        view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_8))
            .child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .flex_1()
                    .min_w(px(0.0))
                    .child(t(plan.work_folder.clone()))
                    .child(line(
                        words::work_folder_free(plan)
                            .map(|b| format!(" · {} free", decimal_size(b)))
                            .unwrap_or_default(),
                        p.muted,
                    )),
            )
            .child(
                small_button("Change…", Kind::Plain, true, act(&a.work_folder))
                    .test_id("pipeline-work-folder-change"),
            ),
    );
    lines.push(muted(if page.is_atac() {
        atac::work_review(page.input_bytes, page.chip(), page.cut())
    } else {
        words::WORK_FOLDER_REVIEW.into()
    }));
    lines.push(section("In all"));
    lines.push(muted(words::in_all(plan)));
    let all_ready = words::all_ready(plan);
    if !all_ready {
        if let Some(downloads) = words::downloads_line(plan) {
            lines.push(muted(downloads));
        }
        if !page.is_atac() {
            lines.push(muted(words::estimates_line(&page.device)));
        }
    }
    if let Some(atac) = &plan.atac {
        lines.push(muted(if page.cut() {
            // Measured on phase 3's runs and recalculated without the heat
            // maps (Juanjose, 2026-12-10).
            format!("Sizes and times are measured on Sandhill’s CUT&RUN and CUT&Tag runs on a server’s 16 cores, without nf-core’s heat maps. The server line (8 cores, 32 GB) is a first estimate until a run on {} measures it.", page.device.label)
        } else {
            format!("Sizes, times and the server line (8 cores, 32 GB) are first estimates until a run on {} measures them.", page.device.label)
        }));
        for warning in atac
            .warnings
            .iter()
            .filter(|w| !w.starts_with("The server is below the initial estimate"))
        {
            lines.push(mark_line(
                GuidedOutcome::Warning,
                words::curly(warning),
                true,
            ));
        }
    }
    lines.push(
        view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_8))
            .child(
                view()
                    .flex_1()
                    .min_w(px(0.0))
                    .child(line(words::FILES_LINE, p.muted)),
            )
            .child(
                small_button(
                    if guide.show_files {
                        "Hide the Files"
                    } else {
                        "Show the Files"
                    },
                    Kind::Plain,
                    true,
                    act(&a.files),
                )
                .test_id("pipeline-show-files"),
            ),
    );
    if guide.show_files {
        let mut files = view().gap(px(look::GAP_4)).test_id("pipeline-files");
        for f in &plan.files {
            let (name, shown, more) = words::file_shown(&f.path, &f.text);
            files = files
                .child(t(name).font_weight(FontWeight::MEDIUM).pt(px(look::GAP_2)))
                .child(
                    view()
                        .min_w(px(0.0))
                        .p(px(look::GAP_8))
                        .rounded(px(look::CONTROL_RADIUS))
                        .bg(p.ink(look::ROW_HOVER))
                        .child(
                            text(shown)
                                .font_family(look::mono_family)
                                .text_size(move || px(look::small())),
                        ),
                )
                .children(more.map(|m| line(m, p.muted)));
        }
        lines.push(files);
    }
    let verb = match (page.is_atac(), all_ready) {
        (true, true) => "Find Peaks",
        (true, false) => atac::SETUP,
        (false, true) => "Count",
        (false, false) => "Set Up and Count",
    };
    let ready = plan.review.is_some()
        && (plan.scheduler.is_none() || guide.allow_login_node)
        && !guide.sending;
    let mut b = review_box("pipeline-review");
    for l in lines {
        b = b.child(l);
    }
    if let Some(err) = &guide.action_error {
        b = b.child(error_line(err.clone()));
    }
    Some(
        b.child(
            view()
                .flex_row()
                .justify_end()
                .gap(px(look::GAP_8))
                .child(
                    small_button("Cancel", Kind::Plain, true, act(&a.cancel_review))
                        .test_id("pipeline-review-cancel"),
                )
                .child(
                    small_button(verb, Kind::Primary, ready, act(&a.start))
                        .test_id("pipeline-review-run"),
                ),
        ),
    )
}

/// The full pipeline's page.
pub fn body(page: &PipelinePage, a: &PipelineActions) -> View {
    let mut body = column()
        .test_id("pipeline-page")
        .child(title(if page.is_atac() {
            "Find the peaks"
        } else {
            "Count the reads"
        }));
    if let Some(note) = &page.pills {
        body = body.child(pills(Way::Pipeline, note.clone(), &a.way));
    }
    if let Some(transfer) = &page.guide.reference_transfer {
        let card = Card {
            resume: if page.is_atac() {
                atac::CONTINUE
            } else {
                CONTINUE_COUNTING
            },
            server: page.device.label,
        };
        return body
            .child(transfer_view(transfer, &card, &a.transfer))
            .children(page.guide.action_error.clone().map(error_line));
    }
    let phase = phase(page);
    if phase != Phase::Done {
        body = body.child(prose(words::explanation(
            &page.release.0,
            &page.release.1,
            &page.organism,
            page.chip,
            input_dna(page),
        )));
    }
    match phase {
        Phase::Before => {
            body = body.child(will_happen(page));
            if page.way_line {
                let quick = a.way.clone();
                body = body.child(line_button(
                    words::WAY_PIPELINE.into(),
                    small_button(words::USE_QUICK, Kind::Plain, true, move || {
                        quick(Way::Quick)
                    })
                    .test_id("pipeline-way"),
                ));
            }
            body = body
                .children(choices(page, a))
                .children(review(page, a))
                .children(
                    (!page.is_atac()
                        || !page
                            .guide
                            .plan
                            .as_ref()
                            .is_some_and(|plan| plan.containers.chosen.is_none()))
                    .then(|| makes(page.is_atac(), page.chip, cut_makes(page))),
                );
        }
        Phase::Running => body = running(page, a, body),
        Phase::Stopped => body = stopped(page, a, body),
        Phase::Done => body = done(page, a, body),
    }
    if phase != Phase::Before
        && let Some(err) = &page.guide.action_error
    {
        body = body.child(error_line(err.clone()));
    }
    if let Some(err) = &page.guide.state_error {
        body = body.child(error_line(err.clone()));
    }
    body
}

fn reference_line(page: &PipelinePage, state: &PipelineRunState) -> Option<View> {
    if page.is_atac() {
        return atac::bwa_kept(page, state).map(ok_line);
    }
    let reference = page.reference.as_ref()?;
    Some(ok_line(words::reference_ready(
        reference,
        state,
        &words::date_of(page.now),
    )))
}

fn running(page: &PipelinePage, a: &PipelineActions, mut body: View) -> View {
    let state = page.guide.state.as_ref().expect("a state while running");
    let star_built_here = state
        .setup
        .iter()
        .any(|l| l.step == sandhill_proto::PipelineSetupStep::BuildingStarIndex);
    let sub = match state.stage {
        PipelineStage::WaitingForBwaIndex => Some(
            atac::resume_words(&words::waiting_detail(
                &page.device,
                state
                    .atac
                    .as_ref()
                    .and_then(|atac| atac.bwa_builder.as_deref()),
            ))
            .replace("STAR", "BWA"),
        ),
        PipelineStage::WaitingForBowtie2Index => Some(
            atac::resume_words(&words::waiting_detail(
                &page.device,
                state
                    .atac
                    .as_ref()
                    .and_then(|atac| atac.bwa_builder.as_deref()),
            ))
            .replace("STAR", "Bowtie2"),
        ),
        PipelineStage::InstallingNextflow if page.is_atac() => None,
        PipelineStage::InstallingNextflow | PipelineStage::NotStarted => {
            Some(words::then_line(&page.device, star_built_here))
        }
        PipelineStage::WaitingForStarIndex => Some(words::waiting_detail(
            &page.device,
            state.star_builder.as_deref(),
        )),
        _ if page.guide.continued => words::continued_line(state.reused_steps),
        _ => None,
    };
    let head = if page.is_atac() {
        atac::top_line(state, page.guide.continued)
    } else {
        words::top_line(state)
    };
    body = body.child(top(head, sub));
    // The samples done, while they run (Juanjose, 2026-12-07, Q927 C).
    if matches!(
        state.stage,
        PipelineStage::Running | PipelineStage::HandingOver
    ) {
        body = body.child(super::super::view::samples_bar(
            state.completed_samples,
            state.samples.len(),
        ));
    }
    if !page.is_atac()
        && matches!(
            state.stage,
            PipelineStage::InstallingNextflow | PipelineStage::NotStarted
        )
    {
        return body;
    }
    if state.stage != PipelineStage::WaitingForStarIndex && words::setup_matters(state) {
        let pipeline = format!("{} {}", page.release.0, page.release.1);
        let mut list = view().gap(px(look::GAP_4)).test_id("pipeline-setup");
        for l in &state.setup {
            let line = if page.is_atac() {
                atac::setup_line(l, page, state)
            } else {
                words::setup_line(l, &page.device, &pipeline, &page.organism)
            };
            if let Some((mark, text_)) = line {
                list = list.child(match mark {
                    Mark::Done => ok_line(text_),
                    Mark::Busy => busy_line(text_),
                    Mark::Waiting => waiting_line(text_),
                });
                if page.is_atac()
                    && l.step == sandhill_proto::PipelineSetupStep::BuildingBwaIndex
                    && l.state == PipelineStepState::Running
                {
                    list = list.child(waiting_line("Then keeping it for later runs."));
                }
            }
        }
        body = body.child(list);
    } else if state.stage != PipelineStage::WaitingForStarIndex {
        body = body.children(reference_line(page, state));
    }
    // The metro map, from the moment Nextflow runs (docs/design/metro-map-plan.md).
    if matches!(
        state.stage,
        PipelineStage::Running | PipelineStage::HandingOver
    ) {
        body = body.children(pipeline_map(state, true, a.map.clone()));
    }
    body.child(rows(state, false, page.is_atac()))
}

/// The run's metro map, when the daemon sends one this app can draw.
fn pipeline_map(
    state: &PipelineRunState,
    running: bool,
    acts: Option<crate::quick::guided::reads::metro::MapActs>,
) -> Option<View> {
    let map = state.map.as_ref()?;
    // Before Nextflow's first step there is nothing to map.
    let started = map.stations.iter().any(|s| {
        !matches!(
            s.state,
            sandhill_proto::PipelineStationState::Waiting
                | sandhill_proto::PipelineStationState::NotInRun
        )
    }) || running;
    started
        .then(|| crate::quick::guided::reads::metro::MapRun::pipeline(map, running))?
        .map(|run| crate::quick::guided::reads::metro::section(run, acts))
}

/// A row per sample with its state and numbers, then the study's rows.
pub(crate) fn rows(state: &PipelineRunState, stopped: bool, is_atac: bool) -> View {
    // ChIP-seq: each sample's control in its own column, and the
    // controls under the samples (drawn as `running`, approved on
    // 2026-12-08).
    // CUT&RUN and CUT&Tag: only nf-core/cutandrun's runs have Sandhill's
    // count as a study row (drawn as `running`, approved on 2026-12-09).
    let cut = state
        .study
        .iter()
        .any(|row| row.step == PipelineStudyStep::CountingFragments);
    let chip = state.samples.iter().any(atac::is_control) || cut;
    let atac_headings: [&str; 3] = if cut {
        ["Read pairs", "Usable fragments", "Peaks"]
    } else if chip {
        ["Reads", "Usable reads", "Peaks"]
    } else {
        ["Read pairs", "Usable fragments", "Peaks"]
    };
    let p = gp();
    let row_h = if is_atac {
        look::dense_row()
    } else {
        look::row()
    };
    let paired = state.samples.iter().all(|s| s.paired);
    let bold_cell = |s: &str| cell_text(s.to_string()).font_weight(FontWeight::SEMIBOLD);
    let mark_cell = |name: &str, color: AdaptiveColor, words_: String| {
        view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_4))
            .child(icon(name, look::icon_small, color))
            .child(cell_text(words_))
    };
    let busy_cell = |words_: String| {
        view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_4))
            .child(look::motion::spinner(look::icon_small))
            .child(cell_text(words_))
    };
    let study_label = |step: PipelineStudyStep| {
        if cut {
            words::cut_study_row(step)
        } else if chip {
            words::chip_study_row(step)
        } else {
            words::study_row(step)
        }
    };
    use look::columns::{column as fits, mark, words as face};
    let (name_least, state_least) = if is_atac { (5.2, 7.6) } else { (6.0, 9.0) };
    let mut names = fits("Sample").words(state.samples.iter().map(|s| &s.name));
    if !is_atac {
        // The study's rows stand under the samples' names.
        names = names.words(state.study.iter().map(|r| study_label(r.step)));
    }
    let name_w = names.least(row_h * name_least).width();
    let assigned = || {
        (state.samples.iter())
            .filter_map(|s| s.atac.as_ref())
            .map(|a| &a.sample.assignment)
    };
    let group_w = if is_atac {
        fits("Group")
            .words(assigned().map(|a| &a.group))
            .least(row_h * 4.0)
            .width()
    } else {
        0.0
    };
    // A failure's reason may be long: it is cut, whole under the pointer.
    let state_w = fits("State")
        .holds(face().widest(state.samples.iter().map(words::row_state)) + mark())
        .least(row_h * state_least)
        .width();
    let atac_numbers: Vec<_> = if is_atac {
        state
            .samples
            .iter()
            .map(|s| {
                [
                    atac::run_number(s.reads, s.paired),
                    atac::run_number(s.atac.as_ref().and_then(|a| a.usable_fragments), s.paired),
                    s.atac
                        .as_ref()
                        .and_then(|a| a.peaks)
                        .map(crate::quick::guided::count)
                        .unwrap_or_default(),
                ]
            })
            .collect()
    } else {
        Vec::new()
    };
    let paired_heading = if paired { "Read pairs" } else { "Reads" };
    let rna_numbers: Vec<[String; 2]> = state.samples.iter().map(sample_numbers).collect();
    let widths = if is_atac {
        std::array::from_fn(|i| {
            numeric_column_width(
                atac_headings[i],
                atac_numbers.iter().map(|row| row[i].as_str()),
            )
        })
    } else {
        let number = |heading: &str, i: usize, least: f32| {
            fits(heading)
                .digits(rna_numbers.iter().map(|row| &row[i]))
                .least(row_h * least)
                .width()
        };
        [
            number(paired_heading, 0, 3.2),
            number("Aligned", 1, 2.6),
            0.0,
        ]
    };
    let [reads_w, aligned_w, _] = widths;
    let control_w = if chip {
        fits("Control")
            .words(assigned().filter_map(|a| a.control.as_ref()))
            .least(row_h * 5.2)
            .width()
    } else {
        0.0
    };
    let mut header = table_row(true, false)
        .test_id("pipeline-headings")
        .child(cell(name_w).child(bold_cell("Sample")))
        .children(is_atac.then(|| cell(group_w).child(bold_cell("Group"))))
        .children(chip.then(|| cell(control_w).child(bold_cell("Control"))))
        .child(cell(state_w).child(bold_cell("State")));
    if is_atac {
        for (heading, width) in atac_headings.into_iter().zip(widths) {
            header = header.child(numeric_cell(width, bold_cell(heading)));
        }
    } else {
        header = header
            .child(cell(reads_w).items_end().child(bold_cell(paired_heading)))
            .child(cell(aligned_w).items_end().child(bold_cell("Aligned")));
    }
    let mut table = table_box().test_id("pipeline-rows").child(header);
    let mut order: Vec<_> = state.samples.iter().enumerate().collect();
    order.sort_by_key(|(_, s)| atac::is_control(s));
    let mut controls_said = false;
    for (ix, s) in order {
        if chip && atac::is_control(s) && !controls_said {
            controls_said = true;
            table = table.child(
                table_row(true, false).test_id("pipeline-controls").child(
                    row()
                        .gap(px(look::GAP_8))
                        .child(bold_cell("Controls"))
                        .child(
                            cell_text(
                                "Aligned and filtered like the samples; no peaks of their own.",
                            )
                            .text_color(p.muted),
                        ),
                ),
            );
        }
        let state_cell: View = match s.stage {
            PipelineSampleStage::Done => mark_cell("step.done", p.ok, "Done".into()),
            PipelineSampleStage::Failed => match words::failed_reason(&s.name, &state.failures) {
                Some(why) => view()
                    .flex_row()
                    .items_center()
                    .gap(px(look::GAP_4))
                    .child(icon("step.failed", look::icon_small, p.err))
                    .child(cut_text(format!("Failed · {why}"), |t| t)),
                None => mark_cell("step.failed", p.err, "Failed".into()),
            },
            _ if stopped => view().child(cell_text("Stopped").text_color(p.muted)),
            PipelineSampleStage::Waiting if !s.retrying => {
                view().child(cell_text("Waiting").text_color(p.muted))
            }
            _ => busy_cell(words::row_state(s).into()),
        };
        if let Some(values) = atac_numbers.get(ix) {
            let atac_data = s.atac.as_ref();
            table =
                table.child(
                    table_row(false, ix % 2 == 1)
                        .test_id(&format!("pipeline-progress-{ix}"))
                        .child(cell(name_w).child(cell_text(s.name.clone())))
                        .child(
                            cell(group_w).child(cell_text(
                                atac_data
                                    .map(|a| a.sample.assignment.group.clone())
                                    .unwrap_or_default(),
                            )),
                        )
                        .children(chip.then(|| {
                            let control = atac_data
                                .and_then(|a| a.sample.assignment.control.clone())
                                .unwrap_or_else(|| "–".into());
                            cell(control_w).child(cell_text(control))
                        }))
                        .child(cell(state_w).child(state_cell))
                        .children(values.iter().zip(widths).enumerate().map(
                            |(i, (value, width))| {
                                let value = if i == 2 && atac::is_control(s) {
                                    "–".to_owned()
                                } else {
                                    value.clone()
                                };
                                numeric_cell(width, cell_text(value).tabular_nums())
                            },
                        )),
                );
        } else {
            table = table.child(sample_row(
                ix,
                s,
                state_cell,
                &rna_numbers[ix],
                (name_w, state_w, reads_w, aligned_w),
            ));
        }
    }
    // The study's own steps as a small table of their own under the
    // samples' (Juanjose, 2026-12-14, Q1335; a second header inside it
    // until then).
    let mut study = None;
    let mut study_columns = 0.0;
    if !state.study.is_empty() {
        let (study_w, study_state_w) = if is_atac {
            // A label longer than the samples' first columns ("Counting the
            // fragments in the peaks · Sandhill, after nf-core", cut off on
            // the CTCF run) takes room from the study's State column, whose
            // words are short; the two tables are one width.
            let first = name_w + group_w + control_w;
            let whole = first + state_w + widths.iter().sum::<f32>();
            let study_w = fits("The study")
                .words(state.study.iter().map(|r| study_label(r.step)))
                .least(first)
                .width()
                + look::GAP_2;
            (study_w, (whole - study_w).max(row_h * 5.0))
        } else {
            (name_w, state_w)
        };
        study_columns = study_w + study_state_w;
        let study_header = table_row(true, false)
            .child(cell(study_w).child(bold_cell("The study")))
            .child(cell(study_state_w).child(bold_cell("State")));
        let mut study_table = table_box().test_id("pipeline-study").child(if is_atac {
            study_header
        } else {
            study_header.child(cell(reads_w)).child(cell(aligned_w))
        });
        for (ix, r) in state.study.iter().enumerate() {
            let state_cell: View = match r.state {
                PipelineStepState::Done => mark_cell("step.done", p.ok, "Done".into()),
                PipelineStepState::Failed => mark_cell("step.failed", p.err, "Failed".into()),
                PipelineStepState::Running if !stopped => busy_cell("Running".into()),
                _ if stopped => view().child(cell_text("Stopped").text_color(p.muted)),
                _ => view().child(cell_text("Waiting").text_color(p.muted)),
            };
            let state_cell = if is_atac && r.step == PipelineStudyStep::GroupTracks {
                cut_text(group_states(state, r.state), |t| t.text_color(p.muted))
            } else {
                state_cell
            };
            let row = table_row(false, ix % 2 == 1)
                .test_id(&format!("pipeline-study-{ix}"))
                .child(cell(study_w).child(cell_text(study_label(r.step))))
                .child(cell(study_state_w).child(state_cell));
            study_table = study_table.child(if is_atac {
                row
            } else {
                row.child(cell(reads_w)).child(cell(aligned_w))
            });
        }
        study = Some(study_table);
    }
    let columns =
        (name_w + group_w + control_w + state_w + widths.iter().sum::<f32>()).max(study_columns);
    let fit = |table: View| scrolling_table(table, columns);
    match study {
        Some(study) => view()
            .gap(px(look::GAP_12))
            .min_w(px(0.0))
            .child(fit(table))
            .child(fit(study)),
        None => fit(table),
    }
}

fn group_states(state: &PipelineRunState, fallback: PipelineStepState) -> String {
    use PipelineStepState as S;
    let labels = [
        (S::Running, "Running"),
        (S::Done, "Done"),
        (S::Failed, "Failed"),
        (S::Waiting, "Waiting"),
    ];
    let text = state
        .atac
        .as_ref()
        .map(|atac| {
            labels
                .iter()
                .filter_map(|(key, label)| {
                    let names = atac
                        .groups
                        .iter()
                        .filter(|g| g.state == *key)
                        .map(|g| g.group.clone())
                        .collect::<Vec<_>>();
                    (!names.is_empty()).then(|| format!("{label}: {}", words::listed(&names)))
                })
                .collect::<Vec<_>>()
                .join(" · ")
        })
        .unwrap_or_default();
    if text.is_empty() || matches!(fallback, S::Done | S::Waiting) {
        labels
            .iter()
            .find(|(key, _)| *key == fallback)
            .map_or(text, |(_, word)| (*word).into())
    } else {
        text
    }
}

/// A sample's reads and the share aligned, once it is done.
fn sample_numbers(s: &PipelineSampleProgress) -> [String; 2] {
    use crate::quick::guided::reads::words::{percent, reads_cell};
    if s.stage != PipelineSampleStage::Done {
        return Default::default();
    }
    [
        s.reads.map(reads_cell).unwrap_or_default(),
        s.percent_aligned.map(percent).unwrap_or_default(),
    ]
}

fn sample_row(
    ix: usize,
    s: &PipelineSampleProgress,
    state_cell: View,
    [reads, aligned]: &[String; 2],
    (name_w, state_w, reads_w, aligned_w): (f32, f32, f32, f32),
) -> View {
    let number = |width: f32, said: &str| {
        cell(width)
            .items_end()
            .child(cell_text(said.to_string()).tabular_nums())
    };
    table_row(false, ix % 2 == 1)
        .test_id(&format!("pipeline-progress-{ix}"))
        .child(cell(name_w).child(cell_text(s.name.clone())))
        .child(cell(state_w).child(state_cell))
        .child(number(reads_w, reads))
        .child(number(aligned_w, aligned))
}

/// A question asked in its row: bold words, one line, Cancel before the
/// verb; Escape is Cancel.
pub(crate) fn ask_row(
    question: String,
    detail: String,
    verb: &str,
    danger: bool,
    a: &PipelineActions,
    confirm: &Act,
) -> View {
    let p = gp();
    let escape = a.cancel_ask.clone();
    on_key("escape", move |_| escape());
    view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_8))
        .px(px(look::GAP_8))
        .py(px(look::GAP_4))
        .min_h(move || px(look::row()))
        .max_w(px(GUIDE_CARD_WIDTH))
        .rounded(px(look::CONTROL_RADIUS))
        .bg(p.ink(look::ROW_HOVER))
        .test_id("pipeline-ask")
        .child(
            // The question over its line, which wraps beside the buttons.
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(look::GAP_2))
                .child(t(question).font_weight(FontWeight::SEMIBOLD))
                .child(t(detail)),
        )
        .child(
            small_button("Cancel", Kind::Plain, true, act(&a.cancel_ask))
                .test_id("pipeline-ask-cancel"),
        )
        .child(
            widgets::verb_button(verb, danger, widgets::Size::Row, true, act(confirm))
                .test_id("pipeline-ask-confirm"),
        )
}

/// The delete's size: the plan's once read, else the state's measure.
fn delete_bytes(page: &PipelinePage, kind: PipelineDeleteKind, measured: u64) -> u64 {
    page.guide
        .delete_plan
        .as_ref()
        .filter(|plan| plan.kind == kind)
        .map_or(measured, |plan| plan.bytes)
}

/// The work folder after a stop or a failure: its size and Delete, asked in
/// its row.
fn work_after_stop(page: &PipelinePage, a: &PipelineActions) -> Option<View> {
    let state = page.guide.state.as_ref()?;
    let work = state.work_folder.as_ref()?;
    if work.deleting {
        let since = page
            .guide
            .deleting_since
            .map(|s| page.now.saturating_sub(s));
        return Some(
            view()
                .gap(px(look::GAP_2))
                .child(busy_line(words::deleting_line(since)))
                .child(muted(words::deleting_detail(work.bytes, &work.path))),
        );
    }
    if let Some((_, freed)) = page
        .guide
        .freed
        .iter()
        .find(|(k, _)| *k == PipelineDeleteKind::WorkFolder)
    {
        let (head, detail) = words::deleted(
            PipelineDeleteKind::WorkFolder,
            *freed,
            page.guide.work_disk.as_deref(),
        );
        return Some(ok_line(format!("{head}: {detail}")));
    }
    let bytes = work.bytes.filter(|b| *b > 0)?;
    if page.guide.asking == Some(Asking::Delete(PipelineDeleteKind::WorkFolder)) {
        let (q, detail) = words::delete_question(
            PipelineDeleteKind::WorkFolder,
            delete_bytes(page, PipelineDeleteKind::WorkFolder, bytes),
            &work.path,
            false,
        );
        let detail = if page.is_atac() {
            format!(
                "{} in {} are deleted. Continue Finding Peaks won’t be possible after.",
                decimal_size(delete_bytes(page, PipelineDeleteKind::WorkFolder, bytes)),
                work.path
            )
        } else {
            detail
        };
        return Some(ask_row(q.into(), detail, "Delete", true, a, &a.delete));
    }
    let ask = a.ask_delete.clone();
    Some(line_button(
        words::work_after_stop(bytes, &work.path),
        small_button(
            &words::delete_button(PipelineDeleteKind::WorkFolder, bytes),
            Kind::Plain,
            !page.guide.sending,
            move || ask(PipelineDeleteKind::WorkFolder),
        )
        .test_id("pipeline-delete-work"),
    ))
}

fn failure_buttons(buttons: &[Button], page: &PipelinePage, a: &PipelineActions) -> Option<View> {
    if buttons.is_empty() {
        return None;
    }
    let mut r = row();
    for b in buttons {
        let label = b.label();
        let on = !page.guide.sending;
        let button = match b {
            Button::UseQuickCount => {
                let way = a.way.clone();
                small_button(label, Kind::Plain, true, move || way(Way::Quick))
                    .test_id("pipeline-use-quick")
            }
            Button::StepLog(path) => {
                let open = a.step_log.clone();
                let path = path.clone();
                small_button(label, Kind::Plain, true, move || open(path.clone()))
                    .test_id("pipeline-step-log")
            }
            Button::FreeSpace => {
                small_button(label, Kind::Plain, true, act(&a.space)).test_id("pipeline-free-space")
            }
            Button::LeaveOut => small_button(label, Kind::Plain, on, act(&a.pick_leave_out))
                .test_id("pipeline-leave-out"),
            Button::TryAgain => small_button(
                label,
                Kind::Plain,
                on && (!page.is_atac()
                    || page.guide.state.as_ref().is_some_and(|s| s.can_continue)),
                act(&a.resume),
            )
            .test_id("pipeline-try-again"),
            Button::Repair => {
                small_button(label, Kind::Plain, true, act(&a.repair)).test_id("pipeline-repair")
            }
            Button::ChangeOrganism => small_button(label, Kind::Plain, true, act(&a.organism))
                .test_id("pipeline-change-organism"),
            Button::ReferenceFolder => {
                small_button(label, Kind::Plain, true, act(&a.reference_folder))
                    .test_id("pipeline-reference-change")
            }
            Button::Send => {
                let transfer = a.transfer.clone();
                small_button(label, Kind::Plain, on, move || {
                    transfer(TransferAction::Open)
                })
                .test_id("pipeline-send")
            }
            Button::ChooseControl => small_button(label, Kind::Plain, on, act(&a.choose_control))
                .test_id("chip-choose-control"),
        };
        r = r.child(button);
    }
    Some(r)
}

/// The failures that stopped the run, each with its ways forward; a sample
/// left out for aligning too little is the end's, not a stop's.
fn shown_failures(page: &PipelinePage) -> Vec<words::Failed> {
    let Some(state) = page.guide.state.as_ref() else {
        return Vec::new();
    };
    state
        .failures
        .iter()
        .filter(|f| f.kind != PipelineFailureKind::LowMapping)
        .map(|f| {
            if page.is_atac() {
                atac::failure(f, state, page)
            } else {
                words::failure(f, state, &page.device, page.container)
            }
        })
        .collect()
}

fn stopped(page: &PipelinePage, a: &PipelineActions, mut body: View) -> View {
    let state = page.guide.state.as_ref().expect("a state when stopped");
    let failures = shown_failures(page);
    let head = if page.guide.stopped_by_you {
        top(
            words::stopped_line(state),
            Some(if page.is_atac() {
                atac::resume_words(words::STOPPED_BY_YOU)
            } else {
                words::STOPPED_BY_YOU.into()
            }),
        )
    } else if let Some((text_, sub)) = failures.iter().find_map(|f| f.top.clone()) {
        top(text_, sub)
    } else if !failures.is_empty() {
        top(words::failed_line(state), None)
    } else {
        top(
            words::stopped_line(state),
            state.message.as_deref().map(words::curly),
        )
    };
    body = body.child(head);
    if state.completed_samples > 0 || page.star_built_here {
        body = body.children(reference_line(page, state));
    }
    for f in &failures {
        if let Some(m) = &f.message {
            body = body.child(error_line(m.clone()));
        }
        if let Some(advice) = &f.advice {
            body = body.child(muted(advice.clone()));
        }
        body = body.children(failure_buttons(&f.buttons, page, a));
    }
    if let Some(Asking::LeaveOut(sample)) = &page.guide.asking {
        let others = state
            .samples
            .iter()
            .filter(|s| &s.name != sample)
            .count()
            .saturating_sub(state.left_out.len());
        let (q, detail) = words::leave_out_question(sample, others);
        let detail = if page.is_atac() {
            atac::resume_words(&detail)
        } else {
            detail
        };
        body = body.child(ask_row(q, detail, "Leave Out", false, a, &a.leave_out));
    }
    // Stopped or failed: the map stays, under the failure's lines.
    body.children(work_after_stop(page, a))
        .children(pipeline_map(state, false, a.map.clone()))
        .child(rows(state, true, page.is_atac()))
}

fn done(page: &PipelinePage, a: &PipelineActions, body: View) -> View {
    let p = gp();
    let Some(state) = page.guide.state.as_ref() else {
        return body.child(muted("Reading the run…"));
    };
    if page.is_atac() {
        return atac::handover(page, state, a, body)
            .children(show_the_map(state, a))
            .children(kept(page, a));
    }
    let missing = words::missing(state);
    let counted = state.samples.len().saturating_sub(missing.len());
    let mut tiles =
        row()
            .gap(px(look::GAP_6))
            .child(text_tile("Samples", counted.to_string(), p.text));
    if let Some(genes) = page.genes {
        tiles = tiles.child(text_tile(
            "Genes",
            crate::quick::guided::count(genes),
            p.text,
        ));
    }
    tiles = tiles.child(text_tile(
        "Time",
        duration(state.elapsed_seconds as i64 * 1000),
        p.text,
    ));
    let open = a.table.clone();
    let mut results = column()
        .child(
            view()
                .child(t(words::done_sentence(state)).max_w(|| px(look::reading_measure())))
                .test_id("pipeline-done-sentence"),
        )
        .child(tiles)
        .child(result_table(
            "Gene counts",
            small_button("Open Table", Kind::Plain, true, move || open())
                .test_id("pipeline-open-gene_counts"),
        ))
        .children(show_the_map(state, a));
    // A sample nf-core left out of the counts for aligning too little.
    for f in state
        .failures
        .iter()
        .filter(|f| f.kind == PipelineFailureKind::LowMapping)
    {
        let Some(sample) = &f.sample else {
            continue;
        };
        let aligned = state
            .samples
            .iter()
            .find(|s| &s.name == sample)
            .and_then(|s| s.percent_aligned);
        results = results
            .child(mark_line(
                GuidedOutcome::Warning,
                words::low_mapping_line(sample, aligned, &page.organism),
                true,
            ))
            .child(
                view().pl(px(18.0)).child(
                    row()
                        .child(
                            small_button(
                                Button::ChangeOrganism.label(),
                                Kind::Plain,
                                true,
                                act(&a.organism),
                            )
                            .test_id("pipeline-change-organism"),
                        )
                        .child(line(words::go_on_line(counted, missing.len() > 1), p.muted)),
                ),
            );
    }
    let mut notes = column()
        .gap(px(look::GAP_8))
        .max_w(px(super::super::view::READS_NOTE_WIDTH));
    if let Some((same, text_)) = &page.library {
        notes = notes.child(mark_line(
            if *same {
                GuidedOutcome::Pass
            } else {
                GuidedOutcome::Warning
            },
            text_.clone(),
            false,
        ));
    }
    notes = notes.child(ok_line(words::COUNTS_FROM_STAR));
    if page.star_built_here
        && let Some(index) = &state.star_index
    {
        let build = page
            .guide
            .plan
            .as_ref()
            .map_or(3600, |plan| plan.reference.star_index.build_seconds);
        notes = notes.child(ok_line(words::star_kept_line(index, &page.device, build)));
    }
    notes = notes.child(look_at_note(words::NEXT_STEP_NOTE));
    let body = beside_notes(page.wide, body, results, notes);
    body.children(kept(page, a))
}

/// The run's top line for the map's tab: a peaks run's in its own words
/// ("Found peaks in…"), else the full pipeline's.
pub(crate) fn map_top_line(state: &PipelineRunState) -> String {
    match (state.atac.is_some(), state.stage) {
        // Finished, as the page's first line begins: ChIP-seq's samples
        // without their controls, which have no peaks.
        (true, PipelineStage::Done) => {
            let samples: Vec<_> = state
                .samples
                .iter()
                .filter(|s| !atac::is_control(s))
                .collect();
            let done = if samples.len() == state.samples.len() {
                state.completed_samples
            } else {
                samples
                    .iter()
                    .filter(|s| s.stage == PipelineSampleStage::Done)
                    .count()
            };
            format!(
                "Found peaks in {done} of {} samples in {}.",
                samples.len(),
                duration(state.elapsed_seconds as i64 * 1000)
            )
        }
        (true, _) => atac::top_line(state, state.reused_steps > 0),
        (false, _) => words::top_line(state),
    }
}

/// A finished run's "Show the Map" line, which opens the map's tab with the
/// finished run (`docs/design/metro-map-plan.md`, section 3).
fn show_the_map(state: &PipelineRunState, a: &PipelineActions) -> Option<View> {
    let open = a.map.as_ref()?.open.clone()?;
    let map = state.map.as_ref()?;
    crate::quick::guided::reads::metro::MapRun::pipeline(map, false)?;
    Some(
        line_button(
            "Each step of the run, on the pipeline's map.".into(),
            small_button("Show the Map", Kind::Plain, true, move || open())
                .test_id("pipeline-show-the-map"),
        )
        .test_id("pipeline-show-the-map-line"),
    )
}

/// A row of "Files the run kept": its picture, its words, its button.
fn kept_row(picture_: View, name: String, detail: String, button: Option<View>) -> View {
    let p = gp();
    view()
        .flex_row()
        .items_start()
        .gap(px(look::GAP_8))
        .px(px(look::GAP_12))
        .py(px(look::GAP_8))
        .min_h(move || px(look::row()))
        .child(view().mt(px(1.0)).flex_none().child(picture_))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(look::GAP_2))
                .child(t(name).font_weight(FontWeight::MEDIUM))
                .child(line(detail, p.muted)),
        )
        .children(button)
}

/// Files the run kept: the alignments and the work folder, each with its
/// size and Delete, asked in its row; deleting the work folder runs as a
/// job.
fn kept(page: &PipelinePage, a: &PipelineActions) -> Option<View> {
    use PipelineDeleteKind as K;
    let p = gp();
    let state = page.guide.state.as_ref()?;
    let freed = |k: K| {
        page.guide
            .freed
            .iter()
            .find(|(kind, _)| *kind == k)
            .map(|(_, b)| *b)
    };
    let asking = |k: K| page.guide.asking == Some(Asking::Delete(k));
    let ask_in_box = |k: K, bytes: u64, place: &str| {
        let (q, detail) = words::delete_question(k, delete_bytes(page, k, bytes), place, true);
        let detail = if page.is_atac() {
            atac::resume_words(&detail)
        } else {
            detail
        };
        ask_row(q.into(), detail, "Delete", true, a, &a.delete)
            .max_w(relative(1.0))
            .rounded(px(0.0))
    };
    let done_mark = || icon("step.done", look::icon, p.ok);
    let mut rows: Vec<View> = Vec::new();
    if let Some(bytes) = freed(K::Alignments) {
        let (head, detail) =
            words::deleted(K::Alignments, bytes, page.guide.results_disk.as_deref());
        rows.push(kept_row(
            view().child(done_mark()),
            head.into(),
            detail,
            None,
        ));
    } else if let Some(al) = state.alignments.as_ref().filter(|al| al.bytes > 0) {
        if asking(K::Alignments) {
            rows.push(ask_in_box(K::Alignments, al.bytes, &al.folder));
        } else {
            let ask = a.ask_delete.clone();
            rows.push(
                kept_row(
                    view().child(picture("bio/alignment", look::icon)),
                    "Alignments".into(),
                    if page.cut() {
                        // Sandhill counts from them (drawn as `done`).
                        format!("A filtered BAM file per sample and per control, with its index, in {}. Sandhill counted the peaks from them: once they are deleted, the counts can’t be made again without a new run.", al.folder)
                    } else if page.chip() {
                        format!("A filtered BAM file per sample and per control, with its index, in {}. The peaks, tracks and counts don’t need them.", al.folder)
                    } else if page.is_atac() {
                        format!("A filtered BAM file per sample and per group, with its index, in {}. The peaks, tracks and counts don’t need them.", al.folder)
                    } else { words::alignments_line(&al.folder) },
                    Some(
                        small_button(
                            &words::delete_button(K::Alignments, al.bytes),
                            Kind::Plain,
                            !page.guide.sending,
                            move || ask(K::Alignments),
                        )
                        .test_id("pipeline-delete-alignments"),
                    ),
                )
                .test_id("pipeline-alignments"),
            );
        }
    }
    if let Some(outputs) = state.atac.as_ref().and_then(|a| a.outputs.as_ref()) {
        if !outputs.tracks.is_empty() || !outputs.peaks.is_empty() {
            let bytes = outputs
                .tracks
                .iter()
                .chain(&outputs.peaks)
                .map(|file| file.bytes)
                .sum();
            let detail = if page.cut() {
                // Drawn as `done` (phase 3): SEACR's peaks, nf-core/cutandrun's folder.
                format!(
                    "Each sample’s and each control’s track, and each sample’s peaks, in results/pipeline/03_peak_calling: {}, for the Signal tab.",
                    decimal_size(bytes)
                )
            } else if let Some(target) = page.chip {
                format!(
                    "Each sample’s and each control’s track, and each sample’s {} peaks, in results/pipeline/bwa: {}, for the Signal tab.",
                    if target.narrow() { "sharp" } else { "wide" },
                    decimal_size(bytes)
                )
            } else if state.atac.as_ref().is_some_and(|a| a.group_tracks_skipped) {
                format!(
                    "Each sample’s track and the narrow peaks, in results/pipeline/bwa: {}, for a genome browser.",
                    decimal_size(bytes)
                )
            } else {
                format!(
                    "Each sample’s and each group’s track and narrow peaks, in results/pipeline/bwa: {}, for a genome browser.",
                    decimal_size(bytes)
                )
            };
            rows.push(kept_row(
                view().child(picture("bio/signal", look::icon)),
                "Tracks and peaks".into(),
                detail,
                None,
            ));
        }
        if let Some(genome) = &outputs.genome {
            rows.push(kept_row(view().child(picture("bio/fasta", look::icon)), "Genome copy".into(),
                format!("nf-core’s copy of the genome, in results/pipeline/genome: {}. Motifs will read sequences from it.", decimal_size(genome.bytes)), None));
        }
    }
    if let Some(bytes) = freed(K::WorkFolder) {
        let (head, detail) = words::deleted(K::WorkFolder, bytes, page.guide.work_disk.as_deref());
        let detail = if page.is_atac()
            && let Some(work) = &state.work_folder
        {
            format!(
                "{} {} and Nextflow’s record of it are deleted.",
                detail.trim_end_matches('.').to_string() + ":",
                work.path
            )
        } else {
            detail
        };
        rows.push(kept_row(
            view().child(done_mark()),
            head.into(),
            detail,
            None,
        ));
    } else if let Some(work) = &state.work_folder {
        if work.deleting {
            let since = page
                .guide
                .deleting_since
                .map(|s| page.now.saturating_sub(s));
            rows.push(kept_row(
                view()
                    .w(move || px(look::icon()))
                    .items_center()
                    .pt(px(look::GAP_2))
                    // The done marks' size in these rows (Juanjose, 2026-12-18).
                    .child(look::motion::spinner(look::icon)),
                if page.is_atac() {
                    "Work folder".into()
                } else {
                    words::deleting_line(since)
                },
                if page.is_atac() {
                    format!("{}. You can go on meanwhile.", words::deleting_line(since))
                } else {
                    words::deleting_detail(work.bytes, &work.path)
                },
                None,
            ));
        } else if let Some(bytes) = work.bytes.filter(|b| *b > 0) {
            if asking(K::WorkFolder) {
                rows.push(ask_in_box(K::WorkFolder, bytes, &work.path));
            } else {
                let ask = a.ask_delete.clone();
                rows.push(
                    kept_row(
                        view().child(icon("folder", look::icon, p.muted)),
                        "Work folder".into(),
                        if page.is_atac() {
                            format!("Nextflow’s working files, in {}. The peaks and counts don’t need them; only Continue Finding Peaks would.", work.path)
                        } else { words::work_line(&work.path) },
                        Some(
                            small_button(
                                &words::delete_button(K::WorkFolder, bytes),
                                Kind::Plain,
                                !page.guide.sending,
                                move || ask(K::WorkFolder),
                            )
                            .test_id("pipeline-delete-work"),
                        ),
                    )
                    .test_id("pipeline-work-folder"),
                );
            }
        }
    }
    if rows.is_empty() {
        return None;
    }
    let mut boxed = view()
        .max_w(if page.is_atac() {
            relative(1.0)
        } else {
            px(GUIDE_CARD_WIDTH).into()
        })
        .rounded(px(look::RADIUS))
        .border(px(look::HAIRLINE))
        .border_color(p.line)
        .overflow_hidden()
        .test_id("pipeline-kept");
    for (ix, r) in rows.into_iter().enumerate() {
        boxed = boxed.child(if ix == 0 {
            r
        } else {
            r.border_t(px(look::HAIRLINE)).border_t_color(p.line)
        });
    }
    Some(
        view()
            .gap(px(look::GAP_6))
            .child(
                text(words::KEPT_HEADING)
                    .text_size(move || px(look::label()))
                    .font_weight(FontWeight::SEMIBOLD)
                    .mt(px(look::GAP_6)),
            )
            .child(boxed),
    )
}

/// The footer: the line, then Change… and the verb, Show Log and Stop,
/// Continue Counting, or Continue; Stop asks in its row.
pub fn footer(page: &PipelinePage, a: &PipelineActions) -> View {
    if page.guide.reference_transfer.is_some() {
        return view();
    }
    let p = gp();
    let phase = phase(page);
    let guide = page.guide;
    let state = guide.state.as_ref();
    let log_on = state.is_some_and(|s| s.terminal.is_some());
    let log =
        || small_button("Show Log", Kind::Plain, log_on, act(&a.log)).test_id("pipeline-show-log");
    match phase {
        Phase::Before => {
            let plan = guide.plan.as_ref();
            let refused = plan
                .map(|plan| words::refusals(&page.device, plan))
                .unwrap_or_default();
            let verb = if page.is_atac() {
                atac::review_footer(plan)
            } else if plan.is_some_and(words::all_ready) {
                "Count the Reads"
            } else {
                "Set Up and Count"
            };
            let change = small_button(
                if guide.choices {
                    "Hide Choices"
                } else {
                    "Change…"
                },
                Kind::Plain,
                plan.is_some() && !guide.sending,
                act(&a.change),
            )
            .test_id("pipeline-change");
            let go = small_button(
                verb,
                Kind::Primary,
                plan.is_some() && refused.is_empty() && !guide.sending && page.groups_ready,
                act(&a.review),
            )
            .test_id("pipeline-set-up");
            if page.is_atac() && !page.groups_ready {
                return footer_bar(
                    Some(("warning", p.warn)),
                    crate::quick::guided::reads::atac::CONFIRM_FIRST.into(),
                    vec![change, go],
                );
            }
            match refused.first() {
                Some(r) => footer_bar(Some(("warning", p.warn)), r.text.clone(), vec![change, go]),
                None => footer_bar(
                    None,
                    if page.second {
                        "Count the same reads again, with the full pipeline.".into()
                    } else {
                        "Run this step to continue.".into()
                    },
                    vec![change, go],
                ),
            }
        }
        Phase::Running if guide.stop_asked => {
            let (q, detail) = words::STOP_QUESTION;
            stop_row(q, detail.into(), &a.stop_cancel, &a.stop, "pipeline")
        }
        Phase::Running => {
            let state = state.expect("a state while running");
            footer_bar(
                Some((super::super::view::SPINNER, p.running)),
                if page.is_atac() {
                    atac::footer_running(state)
                } else {
                    words::footer_running(state)
                },
                vec![
                    log(),
                    stop_button("Stop", !guide.sending, act(&a.stop_ask)).test_id("pipeline-stop"),
                ],
            )
        }
        Phase::Stopped => {
            let state = state.expect("a state when stopped");
            let failures = shown_failures(page);
            let resume = failures.iter().all(|f| f.resume);
            let message = match failures.first() {
                Some(f) if !guide.stopped_by_you => f.footer.clone(),
                _ => words::stopped_footer(state),
            };
            let mut buttons = vec![log()];
            let fragment = state
                .failures
                .iter()
                .find(|f| f.kind == PipelineFailureKind::FragmentLength)
                .and_then(|f| f.sample.clone());
            if let Some(sample) = fragment.filter(|_| state.can_continue) {
                let fix = a.resume_with_fragment.clone();
                buttons.push(
                    small_button(
                        atac::WITH_FRAGMENT,
                        Kind::Primary,
                        !guide.sending,
                        move || fix(sample.clone()),
                    )
                    .test_id("chip-continue-with-fragment"),
                );
            } else if page.is_atac()
                && state.can_continue
                && state
                    .failures
                    .iter()
                    .any(|f| f.kind == PipelineFailureKind::GroupTrackMemory)
            {
                buttons.push(
                    small_button(
                        atac::WITHOUT_TRACKS,
                        Kind::Primary,
                        !guide.sending,
                        act(&a.resume_without_tracks),
                    )
                    .test_id("atac-continue-without-group-tracks"),
                );
            } else if state.can_continue && resume {
                // Sandhill's count failed after nf-core/cutandrun ended:
                // continuing reuses nf-core's finished steps and counts again.
                let count_again = state
                    .failures
                    .iter()
                    .any(|f| f.kind == PipelineFailureKind::CountFailed);
                buttons.push(
                    small_button(
                        if count_again {
                            atac::COUNT_AGAIN
                        } else if page.is_atac() {
                            atac::CONTINUE
                        } else {
                            "Continue Counting"
                        },
                        Kind::Primary,
                        !guide.sending,
                        act(&a.resume),
                    )
                    .test_id("pipeline-continue"),
                );
            }
            footer_bar(Some(("warning", p.warn)), message, buttons)
        }
        Phase::Done => {
            let next = small_button("Continue", Kind::Primary, true, act(&a.next))
                .test_id("guided-continue");
            if page.is_atac() {
                let deleting = state
                    .and_then(|s| s.work_folder.as_ref())
                    .is_some_and(|w| w.deleting);
                let since = guide.deleting_since.map(|s| page.now.saturating_sub(s));
                return if deleting {
                    footer_bar(
                        Some(("warning", p.warn)),
                        words::deleting_line(since),
                        vec![log(), next],
                    )
                } else {
                    footer_bar(
                        Some(("step.done", p.ok)),
                        "Ready to continue".into(),
                        vec![log(), next],
                    )
                };
            }
            match state.filter(|s| !words::missing(s).is_empty()) {
                Some(state) => footer_bar(
                    Some(("warning", p.warn)),
                    words::left_out_footer(state),
                    vec![log(), next],
                ),
                None => footer_bar(
                    Some(("step.done", p.ok)),
                    "Ready to continue".into(),
                    vec![log(), next],
                ),
            }
        }
    }
}
