//! Where the Guide meets the image view (`crate::images`): a field opened
//! as a tab after the Guide, and the small pictures in the step pages.
//! Until the image view is built these draw a black square and open the
//! field's file.

use nsh_core::prelude::*;

use crate::workbench::Workbench;

/// Opens `field` of the analysis at `project` in the image view.
pub fn open_field(wb: &Workbench, project: String, field: String) {
    let _ = (wb, project, field);
}

/// A small picture of `field`, `width` points wide, or a close-up.
pub fn small_view(
    wb: &Workbench,
    project: String,
    field: String,
    width: f32,
    crop: Option<[u32; 4]>,
) -> View {
    let _ = (wb, project, field, crop);
    super::view::black(width)
}
