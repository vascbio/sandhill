//! Find Changed Genes' form (`render_find_changed_genes` and its `de_*`
//! parts in `app/src/view/quick/differential.rs`): the method, the
//! question (a ready-made design, chosen pairs, or one's own formula),
//! batch handling, and Run.

use nsh_core::prelude::*;
use sandhill_proto::QuickCardTable;

use super::gp;
use crate::quick::Quick;
use crate::workbench::Workbench;

pub(crate) fn find_changed_genes(_wb: &Workbench, _q: &Quick, _table: &QuickCardTable) -> View {
    let p = gp();
    view().child(super::line("Find Changed Genes is being ported.", p.muted))
}
