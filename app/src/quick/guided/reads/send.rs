//! Download on This Mac and Send (`docs/design/fastq-bulk-plan.md`,
//! section 4 and phase 3): for a server that can't reach the reference's
//! download site, this Mac downloads the same pinned files and sends them
//! over the open Sandhill connection; the server checks them and builds
//! its own index.

use crate::workbench::Workbench;

impl Workbench {
    /// Download on This Mac and Send: its review, in place.
    pub fn reads_send_open(&self) {}
}
