//! Start an Analysis from a plan, before sequencing (Juanjose, 2026-12-07,
//! Q840; `docs/design/experiment-design-plan.md`, section 1; drawn in
//! `docs/design/ui/experiment-design/experiment-design-page.html`,
//! section 1A): "An experiment I'm planning" on the first page, then
//! "What will you sequence?", then Name and place with "Keep it on:". Create
//! makes an analysis with no data yet, opening on Experiment design.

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
/// ATAC-seq's planning is the plan's phase 3; single-cell and images aren't
/// planned (section 7).
const LATER_LINE: &str =
    "Planning for Bulk ATAC-seq, single-cell RNA-seq and microscope images comes later.";
const PLACE_LINE: &str = "Sandhill makes a folder for the analysis, with your plan in design/, links to the reads in data/ once they come, the results in results/ and the report.";
const SAME_DEVICE: &str =
    "The reads must come to the device the plan is kept on: Your reads looks for them there.";

/// The first page's choice: on to "What will you sequence?".
pub fn start() {
    let s = setup();
    batch(|| {
        s.planning.set(true);
        s.from_fastq.set(false);
        s.stage.set(Stage::Plan);
        s.problem.set(None);
    });
}

/// "What will you sequence?": Bulk RNA-seq, on to Name and place.
pub fn choose(kind: GuidedKind) {
    let s = setup();
    batch(|| {
        s.kind.set(kind);
        s.language.set(sandhill_proto::GuidedLanguage::R);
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
    page.child(heading("What will you sequence?"))
        .child(choice(
            "analysis-plan-bulk",
            GuidedKind::BulkRnaseq.label(),
            BULK_PLAN_LINE,
            || choose(GuidedKind::BulkRnaseq),
        ))
        .child(widgets::small(LATER_LINE, p.muted))
        .child(row().child(back(Stage::Question)))
}

/// Name and place for a plan: today's page with "Keep it on:".
pub fn place_page(w: &Welcome, page: View) -> View {
    let s = setup();
    // Drawn again as devices connect or go.
    w.machines.with(|_| ());
    let host = s.plan_host.get();
    let hosts: Vec<String> = w
        .hosts()
        .into_iter()
        .filter(|h| h == LOCAL || w.daemon(h).is_some())
        .collect();
    let connected = w.daemon(&host).is_some();
    let creating = s.creating.get();
    let has_parent = s.parent.with(Option::is_some);
    let keep_on = super::reads::device_row("Keep it on:", "analysis-keep-on", &host, hosts, {
        move |h: String| choose_host(h)
    });
    let (change_w, create_w) = (w.clone(), w.clone());
    page.child(heading("Name and place"))
        .child(muted(PLACE_LINE))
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
        .child(muted(SAME_DEVICE))
        .child(row().child(back(Stage::Plan)).child(button(
            if creating { "Creating…" } else { "Create" },
            "analysis-create",
            Kind::Primary,
            !creating && has_parent && connected,
            move || create(&create_w),
        )))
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
