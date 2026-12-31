//! The screen tests as one program, each file a part of it: compiled and
//! linked once instead of a hundred and fifty times. Cargo looks for no other,
//! so a new file gets a line here. `../tools/test.sh --test all icons::` runs
//! one file's tests.
//!
//! Each test puts a home folder of its own in its process's environment, and
//! has that process to itself: `tools/test.sh` gives it one, and under a plain
//! `cargo test` `support::sandhilld` does, or `common::ran_apart` in a test
//! without a daemon.

#![cfg(target_os = "macos")]

// The daemon's tests use the rest of it.
#[allow(dead_code, unused_imports)]
#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

mod agent_deletes;
mod agent_edit_results;
mod agent_kokonut;
mod agent_notes;
mod agent_open_end;
mod agent_pictures;
mod agent_row_order;
mod agent_row_questions;
mod agent_scroll;
mod agent_sign_in;
mod agent_sign_in_appearance;
mod agent_sign_in_codex;
mod agent_sign_in_exit;
mod agent_sign_in_folder;
mod agent_start;
mod agent_start_page;
mod agent_stop;
mod agent_suggestions;
mod agent_take_out;
mod agent_take_out_claude;
mod agent_versions;
mod agents;
mod blots_control;
mod blots_draw_errors;
mod cell_page_backing;
mod closing;
mod code_caret;
mod console;
mod console_prompt;
mod console_prompt_python;
mod console_running;
mod data_copy;
mod device_menu;
mod device_version;
mod document_text;
mod documents_on_disk;
mod dropped_work;
mod edit_menu;
mod edit_menu_chat;
mod editor;
mod editors_made_again;
mod explored_capsule;
mod fastq_start;
mod figure_options;
mod figure_options_dialog;
mod file_history_keeps;
mod files;
mod files_live;
mod find_changed_genes;
mod find_changed_genes_reasons;
mod first_start;
mod focus_ring;
mod fonts_and_console;
mod geo;
mod git;
mod guide_ai;
mod guide_ai_atac;
mod guide_ai_bench;
mod guide_ai_cells;
mod guide_ai_cells_omicverse;
mod guide_ai_cells_python;
mod guide_ai_cells_reads;
mod guide_ai_chip;
mod guide_ai_cut;
mod guide_ai_images;
mod guide_ai_late;
mod guide_ai_other_error;
mod guide_ai_report;
mod guide_ai_signed_out;
mod guide_asked;
mod guide_away;
mod guide_calm;
mod guide_closing;
mod guide_python_pages;
mod guide_report;
mod guide_report_caption;
mod guide_report_methods;
mod guide_sheet_first;
mod guide_stop;
mod guided;
mod guided_notebook_session;
mod guided_python;
mod guided_python_pbmc3k;
mod guided_python_steps;
mod guided_recovery_python;
mod guided_recovery_r;
mod guided_signed_in;
mod headless;
mod history_restore_results;
mod icon_sizes;
mod icon_states;
mod icons;
mod image_figures;
mod images_compare_errors;
mod images_start;
mod input_boxes;
mod layout_capsule;
mod line_ends;
mod linked_quit;
mod linked_save;
mod long_output;
mod message_box_lines;
mod message_box_lines_claude;
mod message_box_presses;
mod missing_packages;
mod missing_project_setup;
mod model_picker;
mod model_pill_width;
mod motion;
mod notebook_language;
mod open_file_on_disk;
mod packages;
mod pathways_page;
mod pointer;
mod python_choice;
mod qpcr_draw_errors;
mod qpcr_figures;
mod quarto_ai;
mod quarto_ai_codex;
mod quarto_ai_kept;
mod quarto_editing;
mod quarto_editing_r;
mod quarto_headings;
mod quarto_page;
mod quarto_pictures;
mod quarto_results_kept;
mod quarto_tabs;
mod quarto_typing;
mod quarto_web_restricted;
mod quarto_web_results;
mod quit;
mod reconnect_keeps_text;
mod remote_csv;
mod remote_previews;
mod remote_saves;
mod save_then_switch;
mod server_helpers;
mod side_tab_names;
mod start_again;
mod start_reopen;
mod step_news;
mod step_runs;
mod step_runs_figures;
mod table_columns;
mod tabs_back;
mod tabs_keep_place;
mod terminal_bar;
mod text_roles;
mod theme_colour;
mod title_tabs;
mod title_tabs_settle;
mod title_usage;
mod viewer_page_backing;
mod welcome;
mod welcome_sidebar;
mod welcome_start;
mod window_frame;

#[test]
fn every_file_is_named() {
    common::every_file_is_named(include_str!("all.rs"), env!("CARGO_MANIFEST_DIR"));
}
