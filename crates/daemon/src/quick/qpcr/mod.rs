//! The RT-qPCR Guide on the device that holds the exports
//! (`docs/design/western-qpcr-plan.md`, sections 10 to 12; phase 1): the
//! exports found and linked, the plates read by Sandhill's own readers,
//! the person's changes applied on top, the targets and their standards,
//! Your samples, and the checks of the wells; then (phase 2) the
//! reference genes and each sample's relative expression. Nothing here
//! runs R: Compare groups' tests and every figure are drawn in the
//! project's R session (`assets/quick/qpcr.R`).

mod calibrate;
mod checks;
mod expression;
mod plan;
mod read;
mod record;
mod reference;
pub(super) use reference::efficiency_words;
pub(crate) mod report;
mod reread;
mod standards;

pub(crate) use read::cells as table_cells;
pub(crate) use record::{
    add_exports, create, find, read_project, save_plates, save_samples, save_targets, save_wells,
};
pub(crate) use reference::{control_guess, save_references};
pub(crate) use reread::out_of_date;

#[cfg(test)]
mod named_tests;
