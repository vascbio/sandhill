//! The daemon's big tests as one program, each file a part of it: compiled and
//! linked once instead of ninety times. Cargo looks for no other, so a new file
//! gets a line here. `tools/test.sh --test all plots::` runs one file's tests.
//!
//! `tools/test.sh` gives each test a process of its own. Under a plain
//! `cargo test` they share one and its environment: a test that changes that
//! begins with `common::ran_apart`.

mod common;

mod agent_accounts;
mod agent_commands;
mod agent_interrupt;
mod agent_lookup;
mod ark;
mod atac_motifs;
mod attach;
mod background_reads;
mod bench_design;
mod blot_gates;
mod blots;
mod bounded_compat;
mod cell_map;
mod chats;
mod chip;
mod cleanup;
mod close_project;
mod codex;
mod codex_native;
mod compare_groups_r;
mod connectors;
mod delimited;
mod design;
mod environments;
mod figure_options;
mod file_history;
mod file_saves;
mod files_live;
mod footprint;
mod geo;
mod ghost;
mod git;
mod git_remote;
mod git_rewrite;
mod guide_stop;
mod guided;
mod guided_python;
mod h5ad;
mod help;
mod idle_agents;
mod imaging;
mod imaging_names;
mod input;
mod install;
mod irkernel;
mod jobs;
mod kernel_language;
mod kernel_sidecar;
mod left_out_r;
mod lifecycle;
mod linked_saves;
mod lsp;
mod mcp;
mod mcp_quarto;
mod output_rules;
mod own_environment;
mod own_lock;
mod pipeline;
mod plot_instructions;
mod plots;
mod preview;
mod project_notes;
mod project_packages;
mod projects;
mod python_letters;
mod qmd_rules;
mod qpcr;
mod qpcr_r;
mod quarto_render;
mod quarto_results;
mod quick;
mod reads;
mod sessions;
mod signal;
mod signal_changed_trial;
mod signal_figure;
mod signal_trial;
mod skills;
mod stats_engine;
mod stats_phase2_r;
mod stats_phase3_r;
mod stats_phase4_r;
mod stats_phase5_r;
mod status_line;
mod step_runs;
mod stuck_kernel;
mod tables;
mod terminals;
mod trust;
mod variables;
mod versions;
mod viewer;
mod viewer_context;

#[test]
fn every_file_is_named() {
    common::every_file_is_named(include_str!("all.rs"), env!("CARGO_MANIFEST_DIR"));
}
