//! Where the Guide meets the image view (`crate::images`): a field opened
//! as a tab after the Guide, and the small pictures in the step pages
//! (question 488).

use nsh_core::prelude::*;
use sandhill_proto::ImageSource;

use crate::workbench::Workbench;

/// Opens `field` of the analysis at `project` in the image view.
pub fn open_field(wb: &Workbench, project: String, field: String) {
    crate::images::open_field(wb, project, field);
}

/// Opens a counting square's field in the image view, zoomed to it.
pub fn open_square(wb: &Workbench, project: String, ask: crate::images::SquareAsk) {
    crate::images::open_square(wb, project, ask);
}

/// A small picture of `field`, `width` points wide, or a close-up.
pub fn small_view(
    wb: &Workbench,
    project: String,
    field: String,
    width: f32,
    crop: Option<[u32; 4]>,
) -> View {
    crate::images::small::small_view(wb, ImageSource::Analysis { project, field }, width, crop)
}
