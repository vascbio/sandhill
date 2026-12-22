//! The AI works the ChIP-seq, CUT&RUN and CUT&Tag Guide on ChIP-seq
//! (`docs/design/ai-guide-plan.md`, “ChIP-seq, CUT&RUN and CUT&Tag”,
//! Juanjose, 2026-12-22), with the walk Bulk ATAC-seq's test takes
//! (`support/guide_peaks.rs`): a transcription factor with Codex, and a
//! wide histone mark, which has no Motifs, with Claude Code.
//!
//! Needs what `guide_ai.rs` needs, and skips with a message as it does.

#![cfg(target_os = "macos")]

use sandhill_proto::{ChipChoice, ChipMethod, ChipSpikeIn, ChipTarget};

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::guide_peaks::works;
use support::guide_world::chip_world;

#[test]
fn the_ai_works_the_chip_seq_guide() {
    let choice = |antibody: &str, target| ChipChoice {
        method: ChipMethod::ChipSeq,
        antibody: antibody.into(),
        target,
        spike_in: ChipSpikeIn::None,
    };
    // Each world puts its own stand-in first on this process's PATH as it
    // opens, so both are made before either opens.
    let (Some(codex), Some(claude)) = (
        chip_world("codex", choice("CTCF", ChipTarget::Factor)),
        chip_world("claude", choice("H3K27me3", ChipTarget::BroadMark)),
    ) else {
        return;
    };
    works(codex, "Codex");
    works(claude, "Claude Code");
}
