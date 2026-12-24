//! The language features of the code editor: completion and its
//! documentation, hover, from the daemon's language servers (Ark for R, the
//! Python server) and the kernels, as `app/src/editor/language/` gets them.

pub mod blanks;
pub mod completion;
pub mod diagnostics;
pub mod doc;
pub mod hover;
pub mod items;
pub mod signature;
pub mod transport;

use std::collections::HashSet;

use nsh_core::prelude::{spawn, untracked};

use crate::notebook::{CellKind, Notebook};
use crate::workbench::{Session, Workbench};
pub use completion::{Language, Source, Start};

/// `r` or `python` for a notebook's language or a script's extension.
pub fn code_language(name: &str) -> Option<&'static str> {
    match name.to_ascii_lowercase().as_str() {
        "r" => Some("r"),
        "python" | "py" | "python3" => Some("python"),
        _ => None,
    }
}

/// The open notebook's running kernel, when it runs `language`: for Ark
/// (R) and for kernels that complete themselves. A Python kernel knows
/// nothing of an R chunk's names, nor an R one of a Python chunk's.
pub(crate) fn sessions(wb: &Workbench, language: &str) -> (Option<String>, Option<String>) {
    let Session::Ready(session) = wb.session.get_untracked() else {
        return (None, None);
    };
    if !kernel_runs(wb, language) {
        return (None, None);
    }
    let kernel = untracked(|| wb.document_kernel()).unwrap_or_default();
    let lsp = (language == "r").then(|| session.clone());
    let kernel = (!kernel.to_ascii_lowercase().contains("ark")).then_some(session);
    (lsp, kernel)
}

/// Whether the open document's kernel runs `language` (`r`, `python`): a
/// Quarto document can have chunks of both.
pub(crate) fn kernel_runs(wb: &Workbench, language: &str) -> bool {
    let kernel = untracked(|| wb.document_kernel());
    wb.kernels.with_untracked(|kernels| {
        let kernel = kernels.iter().find(|k| Some(&k.name) == kernel.as_ref());
        // One not listed any more is taken as it was before.
        kernel.is_none_or(|kernel| kernel.language.eq_ignore_ascii_case(language))
    })
}

/// Where code cell `id` sits in the open document: a notebook's cell, or
/// a script's one editor (whose kernel would be the Console's: until the
/// editor follows it, Ark has no session to serve an R script).
pub fn cell_source(wb: &Workbench, id: &str) -> Option<Source> {
    let nb = wb.notebook.get_untracked()?;
    let index = nb.cells.iter().position(|c| c.id == id)?;
    source_at(wb, &nb, index, notebook_language(&nb, index)?)
}

fn notebook_language(nb: &Notebook, index: usize) -> Option<&'static str> {
    code_language(
        nb.cell_language(index)
            .or(nb.language.as_deref())
            .unwrap_or("r"),
    )
}

fn source_at(wb: &Workbench, nb: &Notebook, index: usize, language: &str) -> Option<Source> {
    // The cells of this cell's language ({python} chunks in an R document
    // are a document of their own).
    let project = wb.project_path()?;
    let cells = nb
        .cells
        .iter()
        .enumerate()
        .filter(|(i, c)| c.kind == CellKind::Code && notebook_language(nb, *i) == Some(language))
        .map(|(i, c)| (i, wb.source_text(&c.id).unwrap_or_else(|| c.source.clone())))
        .collect();
    let (lsp_session, kernel_session) = sessions(wb, language);
    let revision = wb.language.diagnostics.revision(&nb.path, language);
    Some(Source {
        project,
        path: nb.path.clone(),
        language: language.into(),
        script: nb.single_editor(),
        cells,
        cell: index,
        start: None,
        lsp_session,
        kernel_session,
        revision,
    })
}

/// Send one document per language when the notebook's editors first show.
pub(crate) fn notebook_shown(wb: &Workbench, path: String) {
    let wb = wb.clone();
    spawn(async move {
        let Some(nb) = wb.notebook.get_untracked().filter(|nb| nb.path == path) else {
            return;
        };
        let mut shown = HashSet::new();
        for index in 0..nb.cells.len() {
            if let Some(language) = notebook_language(&nb, index)
                && shown.insert(language)
                && let Some(source) = source_at(&wb, &nb, index, language)
            {
                wb.language.diagnostics.edited(&wb, source, true);
            }
        }
    });
}

/// Cell (or script) `id`'s text changed: its document goes to the
/// language server once typing stops.
pub fn edited(wb: &Workbench, id: &str) {
    wb.language.docs.typing();
    wb.language.hover.close();
    if let Some(source) = cell_source(wb, id) {
        wb.language.diagnostics.edited(wb, source, false);
    }
}
