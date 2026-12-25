//! The AI works the ChIP-seq, CUT&RUN and CUT&Tag Guide on ChIP-seq
//! (`docs/design/ai-guide-plan.md`, “ChIP-seq, CUT&RUN and CUT&Tag”,
//! Juanjose, 2026-12-22), with the walk Bulk ATAC-seq's test takes with
//! Codex (`support/guide_peaks.rs`): a wide histone mark, which has no
//! Motifs, with Claude Code.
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
    let choice = ChipChoice {
        method: ChipMethod::ChipSeq,
        antibody: "H3K27me3".into(),
        target: ChipTarget::BroadMark,
        spike_in: ChipSpikeIn::None,
    };
    let Some(w) = chip_world("claude", choice) else {
        return;
    };
    works(w, "Claude Code");
}
