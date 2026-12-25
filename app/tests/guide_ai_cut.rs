//! The AI works the ChIP-seq, CUT&RUN and CUT&Tag Guide on CUT&RUN
//! (`docs/design/ai-guide-plan.md`, “ChIP-seq, CUT&RUN and CUT&Tag”,
//! Juanjose, 2026-12-22): Find changed regions with *E. coli* DNA named,
//! which an agent's run normalises by as the analyst's own does (Q1218).
//! The walk through the other steps is the same for the three methods, and
//! ChIP-seq's test takes it (`guide_ai_chip.rs`).
//!
//! Needs what `guide_ai.rs` needs, and skips with a message as it does.

#![cfg(target_os = "macos")]

use std::fmt::Write as _;
use std::path::Path;
use std::time::Duration;

use sandhill_proto::{
    ATAC_COUNTS, Call, ChipChoice, ChipMethod, ChipSpikeIn, ChipTarget, GuidedStatus, GuidedStepId,
    QuickNormalise, QuickRequest,
};
use serde_json::Value;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::guide_peaks::{open_step, runs_the_same, step, texts, wait_for};
use support::guide_world::{World, chip_world, record};
use support::recovery;

#[test]
fn the_ai_finds_changed_regions_by_the_spike_in() {
    let spiked = ChipChoice {
        method: ChipMethod::CutRun,
        antibody: "AR".into(),
        target: ChipTarget::Factor,
        spike_in: ChipSpikeIn::EColi,
    };
    let Some(mut w) = chip_world("codex", spiked) else {
        return;
    };
    nearby_genes_ran(&w);
    let mut app = recovery::open(
        &w.dir.app_daemon(&w.exe).unwrap(),
        &w.home,
        &w.state,
        &w.project,
    );
    wait_for(&mut app, "id:guide-header");
    wait_for(&mut app, "id:agent-composer");
    open_step(
        &mut app,
        &w.project,
        GuidedStepId::Changed,
        "text:/E. coli spike-in read pairs/",
    );
    app.wait_until(
        "the Guide to finish loading its counts",
        Duration::from_secs(90),
        |screen| screen.enabled("id:guided-run").unwrap_or(false),
    )
    .unwrap_or_else(|err| panic!("{err}\n{}", texts(&app)));
    let id = GuidedStepId::Changed;
    runs_the_same(
        &mut app,
        &w,
        "Codex",
        (id, "Find changed regions"),
        "id:guided-run",
        "choices proposed by",
    );
    let analysis = record(&w.project);
    let chosen = step(&analysis, id)
        .requests
        .iter()
        .find_map(|request| match request {
            QuickRequest::Differential { settings, .. } => settings.normalise,
            _ => None,
        });
    assert_eq!(chosen, Some(QuickNormalise::Spike));

    drop(app);
    let _ = w.serve.kill();
    let _ = w.serve.wait();
}

/// Nearby genes as a run leaves it, with made-up genes: ChIPseeker isn't in
/// every R the tests find.
fn nearby_genes_ran(w: &World) {
    let folder = Path::new(&w.project);
    let counts = std::fs::read_to_string(folder.join(ATAC_COUNTS)).unwrap();
    let mut table =
        String::from("region_id,nearest_gene,nearest_gene_id,distance_to_start,place\n");
    for (i, line) in counts.lines().skip(1).enumerate() {
        let region = line.split('\t').next().unwrap();
        let _ = writeln!(table, "{region},GENE{i},ENSG{i:011},{},Promoter", i * 10);
    }
    let file = "results/nearby/regions_nearby.csv";
    std::fs::create_dir_all(folder.join("results/nearby")).unwrap();
    std::fs::write(folder.join(file), table).unwrap();
    let mut analysis = record(&w.project);
    let nearby = analysis
        .steps
        .iter_mut()
        .find(|step| step.id == GuidedStepId::NearbyGenes)
        .unwrap();
    nearby.status = GuidedStatus::Done;
    nearby.outputs = vec![file.into()];
    let _: Value = recovery::call(
        &w.socket,
        Call::GuidedSave {
            project: w.project.clone(),
            analysis: Box::new(analysis),
        },
    );
}
