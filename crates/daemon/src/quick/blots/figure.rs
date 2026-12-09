//! The blot for a figure and the uncropped blots (section 8; phase 4).

use std::path::Path;

use anyhow::{Result, bail};
use sandhill_proto::{BlotFigureOptions, GuidedBlots};

pub(crate) fn make_figure(
    _project: &Path,
    _expected: u64,
    _options: BlotFigureOptions,
) -> Result<GuidedBlots> {
    bail!("The blot for a figure comes with the next commit of phase 4.")
}
