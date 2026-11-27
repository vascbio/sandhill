//! The Guide's commands for the check aid (`src/checks.rs`), each doing
//! what its click does: `guide tab`, `guide layout guided`, `guide step 2`,
//! `guide run`...
//!
//! - `tab`: the Guide tab; `toggle`: the ☰ menu's Close Guide / Show Guide;
//! - `layout guided|full`: the ☰ menu's Guided layout, on or off;
//! - `step N`: a step's line in the rail (from 1);
//! - `run`, `continue`, `change`: the open step's footer buttons (Run,
//!   Continue, and Change… where it shows or hides the choices); `render`:
//!   the report made into HTML with Quarto; `sc-integrate on|off`: Correct
//!   for Sample Differences; `sc-name CLUSTER NAME`: a cluster's name typed;
//! - `leave SAMPLE REASON`: Leave Out a Sample… with its reason typed;
//! - `figure N`: the open step's figure thumbnail N (from 1), pressed;
//! - `state`: logs the Guide's state: shown or not, the layout, the steps
//!   and their status, the open step and the footer's problem.

use sandhill_proto::GuidedStepId;

use crate::quick::guided::{finished, open_step};
use crate::workbench::Workbench;

pub fn run(wb: &Workbench, line: &str) -> Result<Option<String>, String> {
    let (cmd, arg) = line.split_once(' ').unwrap_or((line, ""));
    let arg = arg.trim();
    let open = || {
        wb.with_quick_untracked(|q| q.analysis.as_ref().and_then(|a| open_step(a, q.step_open)))
            .flatten()
            .ok_or("no guided analysis is open")
    };
    match cmd {
        "figure" => {
            let n: usize = arg.parse().map_err(|_| format!("no figure {arg:?}"))?;
            let id = open()?;
            let file = wb
                .guided_analysis()
                .and_then(|a| a.steps.iter().find(|s| s.id == id).cloned())
                .and_then(|s| s.figures.get(n.saturating_sub(1)).map(|f| f.file.clone()))
                .ok_or(format!("no figure {n} in the open step"))?;
            wb.open_guide_figure(id, &file);
            return Ok(Some(format!("figure: {file}")));
        }
        "tab" => wb.select_guide(),
        "toggle" => wb.toggle_guide_from_menu(),
        "layout" => wb.use_guided_layout(arg == "guided"),
        "step" => {
            let n: usize = arg.parse().map_err(|_| format!("no step {arg:?}"))?;
            let id = wb
                .guided_analysis()
                .and_then(|a| a.steps.get(n.saturating_sub(1)).map(|s| s.id))
                .ok_or(format!("no step {n}"))?;
            wb.guided_open(id);
        }
        "run" => {
            let single_cell = wb
                .guided_analysis()
                .is_some_and(|a| a.kind == sandhill_proto::GuidedKind::SingleCell);
            match (open()?, single_cell) {
                (GuidedStepId::Samples, _) => return Err("Your samples has no Run".into()),
                (GuidedStepId::Quality, true) => wb.sc_run_quality(),
                (GuidedStepId::Quality, false) => wb.guided_run_quality(),
                (GuidedStepId::Normalise, _) => {
                    return Err("Normalise is coming in a later phase.".into());
                }
                (GuidedStepId::Changed, _) => wb.guided_run_changed(),
                (GuidedStepId::Pathways, true) => wb.sc_run_pathways(),
                (GuidedStepId::Pathways, false) => wb.guided_run_pathways(),
                (GuidedStepId::Clusters, _) => wb.sc_run_clusters(),
                (GuidedStepId::Markers, _) => wb.sc_run_markers(),
                (GuidedStepId::Names, _) => wb.sc_run_names(),
                (GuidedStepId::Compare, _) => wb.sc_run_compare(),
                (GuidedStepId::Report, _) => wb.guided_report(false),
            }
        }
        "render" => wb.guided_report(true),
        "sc-integrate" => wb.sc_set_integration(arg == "on"),
        "sc-name" => {
            let (cluster, name) = arg.split_once(' ').ok_or("sc-name CLUSTER NAME")?;
            wb.sc_type_name(cluster, name.trim())?;
        }
        "continue" => {
            let id = open()?;
            let single_cell = wb
                .guided_analysis()
                .is_some_and(|a| a.kind == sandhill_proto::GuidedKind::SingleCell);
            match id {
                GuidedStepId::Samples if single_cell => wb.sc_continue_samples(),
                GuidedStepId::Samples => wb.guided_continue_samples(),
                _ => wb.guided_open_next(id),
            }
        }
        "change" => wb.guided_toggle_choices(open()?),
        "leave" => {
            let (sample, reason) = arg.split_once(' ').ok_or("leave SAMPLE REASON")?;
            wb.guided_leave_out(sample.to_string(), reason.to_string());
        }
        "state" => return Ok(Some(state(wb))),
        other => return Err(format!("unknown Guide command {other:?}")),
    }
    Ok(None)
}

/// What the Guide shows, in one line.
fn state(wb: &Workbench) -> String {
    let shown = nsh_core::prelude::untracked(|| wb.guide_active());
    let visible = wb.guide_tab_visible_untracked();
    let guided = wb.guide.guided.get_untracked();
    let l = wb.layout;
    let panes = format!(
        "files {} agents {} middle {:?}",
        l.show_files.get_untracked(),
        l.show_agents.get_untracked(),
        l.middle_vertical.get_untracked()
    );
    let steps = wb
        .with_quick_untracked(|q| {
            q.analysis.as_ref().map(|a| {
                let open = open_step(a, q.step_open);
                a.steps
                    .iter()
                    .map(|s| {
                        format!(
                            "{}{}={:?}{}",
                            if open == Some(s.id) { "*" } else { "" },
                            s.id.label(),
                            s.status,
                            if finished(s.status) && !s.figures.is_empty() {
                                format!("({} figures)", s.figures.len())
                            } else {
                                String::new()
                            }
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            })
        })
        .flatten()
        .unwrap_or_else(|| "no analysis".into());
    let (busy, error, loaded) = wb
        .with_quick_untracked(|q| (q.busy.clone(), q.error.clone(), q.loaded_in.is_some()))
        .unwrap_or_default();
    format!(
        "guide: tab {visible}, shown {shown}, guided layout {guided}; {panes}; R {}; busy {busy:?}; error {error:?}; steps: {steps}",
        if loaded { "ready" } else { "not ready" }
    )
}
