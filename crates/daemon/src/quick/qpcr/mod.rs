//! The RT-qPCR Guide on the device that holds the exports
//! (`docs/design/western-qpcr-plan.md`, sections 10 to 12; phase 1): the
//! exports found and linked, the plates read by Sandhill's own readers,
//! the person's changes applied on top, the targets and their standards,
//! Your samples, and the checks of the wells. Nothing here runs R.

mod checks;
mod read;
mod record;
mod standards;

pub(crate) use record::{
    create, find, read_project, save_plates, save_samples, save_targets, save_wells,
};
