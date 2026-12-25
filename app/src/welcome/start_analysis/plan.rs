//! Start an Analysis from a plan, before sequencing (Juanjose, 2026-12-07,
//! Q840; `docs/design/done/experiment-design-plan.md`, section 1; drawn in
//! `docs/design/ui/experiment-design/experiment-design-page.html`,
//! section 1A): "An experiment I'm planning" on the first page, then
//! "What will you plan?" with two pills, Sequencing (Bulk RNA-seq, Bulk
//! ATAC-seq, or ChIP-seq, CUT&RUN or CUT&Tag: phase 5 of
//! `docs/design/chip-cut-plan.md`, Q1248) and Blots and qPCR (Western blot or RT-qPCR, phase 5 of
//! `docs/design/western-qpcr-plan.md`, drawing `plan-start`), then Name
//! and place with "Keep it on:", a connected server first for ATAC-seq
//! and This Mac only for the bench. Create makes an analysis with no data
//! yet, opening on Experiment design.

use nsh_core::prelude::*;
use sandhill_link::LOCAL;
use sandhill_proto::{Call, GuidedKind};

use super::super::widgets::{self, Kind, wp};
use super::super::{Welcome, host_label};
use super::{Stage, back, button, choice, file_line, heading, muted, row, setup};
use crate::look;

pub const PLAN_TITLE: &str = "An experiment I’m planning";
pub const PLAN_LINE: &str = "Before sequencing: Sandhill suggests how to prepare the samples and what to ask the sequencing facility for.";
const BULK_PLAN_LINE: &str = "Genes across samples: mRNA, all RNA or small RNA.";
const ATAC_PLAN_LINE: &str = "Open chromatin across samples. Its peaks are found on a server, so the analysis continues there.";
/// The method is Experiment design's first question, with Not decided yet
/// (Q1248), so one row for the three.
const CHIP_PLAN_LINE: &str = "Where a protein or a histone mark sits on the DNA: Sandhill helps choose the method, the control and the reads. Its peaks are found on a server, so the analysis continues there.";
const WESTERN_PLAN_LINE: &str = "Before the gel: Sandhill suggests the loading control, a dilution series and how many experiments, and writes the loading order that Lanes reads back.";
const QPCR_PLAN_LINE: &str = "Before the plates: Sandhill suggests the reference genes, the blanks and how to spread the genes over plates, and writes the plate layout that Your plates reads back.";
/// The pills over the kinds a plan can be for.
pub const PLAN_SEQUENCING: &str = "Sequencing";
pub const PLAN_BENCH: &str = "Blots and qPCR";
/// Where a bench plan's data comes (they run on This Mac, Q1016).
const BLOTS_LATER: &str = "The imager’s pictures come to this Mac later: Your blots asks for them.";
const QPCR_LATER: &str =
    "The PCR machine’s exports come to this Mac later: Your plates asks for them.";
/// Single-cell and images aren't planned (section 7).
const LATER_LINE: &str = "Planning for single-cell RNA-seq and microscope images comes later.";
const PLACE_LINE: &str = "Sandhill makes a folder for the analysis, with your plan in design/, links to the reads in data/ once they come, the results in results/ and the report.";
/// Where the reads may come (phase 2: Continue on… makes the analysis
/// where they are).
const READS_LATER: &str =
    "The reads can come to this Mac or a server later: Your reads asks where they are.";
const ATAC_ON_SERVER: &str = "Its peaks are found on a server: when the reads come, Your reads asks which server holds them.";
const ATAC_ON_MAC: &str = "The plan is kept on This Mac, and the analysis continues on a server when the reads come: its peaks are found only on a server.";

pub fn sample_size() {
    start();
    choose(GuidedKind::SampleSize);
    setup().name.set("Sample size".into());
}

pub fn start() {
    let s = setup();
    batch(|| {
        s.planning.set(true);
        s.from_fastq.set(false);
        s.stage.set(Stage::Plan);
        s.problem.set(None);
    });
}

/// The first connected server, This Mac aside.
fn first_server() -> Option<String> {
    let devices = crate::devices::devices();
    devices
        .hosts()
        .into_iter()
        .find(|h| h != LOCAL && devices.daemon(h).is_some())
}

/// "What will you sequence?": Bulk RNA-seq or Bulk ATAC-seq, on to Name
/// and place. ATAC-seq keeps its plan on a connected server first, since
/// its peaks are found only on a server; with none, on This Mac.
pub fn choose(kind: GuidedKind) {
    let s = setup();
    let server = kind.peaks().then(first_server).flatten();
    batch(|| {
        s.kind.set(kind);
        s.language.set(sandhill_proto::GuidedLanguage::R);
        // Western blot and RT-qPCR run on This Mac.
        if (kind.bench() || kind == GuidedKind::SampleSize) && s.plan_host.get_untracked() != LOCAL
        {
            s.plan_host.set(LOCAL.to_string());
            s.parent.set(None);
        }
        if let Some(server) = server
            && s.plan_host.get_untracked() == LOCAL
        {
            s.plan_host.set(server);
            s.parent.set(None);
        }
        if s.parent.get_untracked().is_none() && s.plan_host.get_untracked() == LOCAL {
            s.parent.set(documents());
        }
        if s.name.get_untracked().trim().is_empty() {
            s.name.set("Planned experiment".into());
        }
        s.stage.set(Stage::Place);
        s.problem.set(None);
    });
}

/// `~/Documents` on this Mac, else the home folder.
fn documents() -> Option<String> {
    let home = crate::settings::home()?;
    let documents = home.join("Documents");
    let folder = if documents.is_dir() { documents } else { home };
    Some(folder.to_string_lossy().into_owned())
}

/// Keep it on: another device; the folder is chosen again there.
pub fn choose_host(host: String) {
    let s = setup();
    if s.plan_host.get_untracked() == host {
        return;
    }
    batch(|| {
        s.parent.set(if host == LOCAL { documents() } else { None });
        s.plan_host.set(host);
        s.problem.set(None);
    });
}

pub fn plan_page(page: View) -> View {
    let p = wp();
    let s = setup();
    page.child(heading("What will you plan?"))
        .child(dynamic(move || {
            let bench = s.bench.get();
            let pills = widgets::choice_tabs(
                &[PLAN_SEQUENCING, PLAN_BENCH],
                Some(usize::from(bench)),
                move |i| setup().bench.set(i == 1),
            )
            .test_id("analysis-plan-pills");
            let list = view().gap(px(look::GAP_8)).child(row().child(pills));
            if bench {
                list.child(choice(
                    "analysis-plan-western-blot",
                    GuidedKind::WesternBlot.label(),
                    WESTERN_PLAN_LINE,
                    || choose(GuidedKind::WesternBlot),
                ))
                .child(choice(
                    "analysis-plan-rtqpcr",
                    GuidedKind::Rtqpcr.label(),
                    QPCR_PLAN_LINE,
                    || choose(GuidedKind::Rtqpcr),
                ))
            } else {
                list.child(choice(
                    "analysis-plan-bulk",
                    GuidedKind::BulkRnaseq.label(),
                    BULK_PLAN_LINE,
                    || choose(GuidedKind::BulkRnaseq),
                ))
                .child(choice(
                    "analysis-plan-atac",
                    GuidedKind::BulkAtacseq.label(),
                    ATAC_PLAN_LINE,
                    || choose(GuidedKind::BulkAtacseq),
                ))
                .child(choice(
                    "analysis-plan-chip",
                    GuidedKind::ChipCut.label(),
                    CHIP_PLAN_LINE,
                    || choose(GuidedKind::ChipCut),
                ))
            }
        }))
        .child(widgets::small(LATER_LINE, p.muted))
        .child(row().child(back(Stage::Question)))
}

/// Name and place for a plan: today's page with "Keep it on:".
pub fn place_page(w: &Welcome, page: View) -> View {
    let s = setup();
    // Drawn again as devices connect or go.
    w.machines.with(|_| ());
    let host = s.plan_host.get();
    let bench = s.kind.get().bench() || s.kind.get() == GuidedKind::SampleSize;
    let hosts: Vec<String> = w
        .hosts()
        .into_iter()
        .filter(|h| h == LOCAL || (!bench && w.daemon(h).is_some()))
        .collect();
    let connected = w.daemon(&host).is_some();
    let creating = s.creating.get();
    let has_parent = s.parent.with(Option::is_some);
    let keep_on = super::reads::device_row("Keep it on:", "analysis-keep-on", &host, hosts, {
        move |h: String| choose_host(h)
    });
    let (change_w, create_w) = (w.clone(), w.clone());
    page.child(heading("Name and place"))
        .child(muted(if s.kind.get() == GuidedKind::SampleSize {
            "Keep the assumptions and results together in a folder."
        } else {
            PLACE_LINE
        }))
        .child(keep_on)
        .children(super::reads::connection(w, &host))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_8))
                .child(text("Name").w(px(110.0)).flex_shrink_0())
                .child(
                    widgets::field(s.name, "Tumour and normal")
                        .flex_1()
                        .test_id("analysis-name"),
                ),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_8))
                .child(file_line("Goes in", s.parent.get()).flex_1())
                .child(button(
                    "Change…",
                    "analysis-change-parent",
                    Kind::Plain,
                    connected,
                    move || super::choose_parent_on(&change_w, setup().plan_host.get_untracked()),
                )),
        )
        .child(muted(match s.kind.get() {
            GuidedKind::SampleSize => "R calculates the numbers on this Mac.",
            GuidedKind::WesternBlot => BLOTS_LATER,
            GuidedKind::Rtqpcr => QPCR_LATER,
            GuidedKind::BulkAtacseq | GuidedKind::ChipCut if host == LOCAL => ATAC_ON_MAC,
            GuidedKind::BulkAtacseq | GuidedKind::ChipCut => ATAC_ON_SERVER,
            _ => READS_LATER,
        }))
        .child(
            row()
                .child(back(if s.kind.get() == GuidedKind::SampleSize {
                    Stage::Question
                } else {
                    Stage::Plan
                }))
                .child(button(
                    if creating { "Creating…" } else { "Create" },
                    "analysis-create",
                    Kind::Primary,
                    !creating && has_parent && connected,
                    move || create(&create_w),
                )),
        )
}

/// Create: the plan's folder on its device, opened there.
pub fn create(w: &Welcome) {
    let s = setup();
    let host = s.plan_host.get_untracked();
    let Some(daemon) = w.daemon(&host) else {
        s.problem.set(Some(format!(
            "{} isn't connected. Connect, then try again.",
            host_label(&host)
        )));
        return;
    };
    let Some(parent) = s.parent.get_untracked() else {
        return;
    };
    let name = s.name.get_untracked().trim().to_string();
    if name.is_empty() {
        s.problem.set(Some(
            "Give the analysis a name: it is the folder's too.".into(),
        ));
        return;
    }
    if s.creating.get_untracked() {
        return;
    }
    s.creating.set(true);
    s.problem.set(None);
    let kind = s.kind.get_untracked();
    let w2 = w.clone();
    w.task(async move {
        let created = daemon
            .call::<String>(Call::GuidedCreatePlan { kind, parent, name })
            .await;
        setup().creating.set(false);
        match created {
            Ok(folder) => {
                setup().clear();
                w2.open_projects_at(host, vec![folder]);
            }
            Err(err) => setup().problem.set(Some(format!("{err:#}"))),
        }
    });
}
