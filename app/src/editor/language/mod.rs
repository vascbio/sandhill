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

use crate::notebook::CellKind;
use crate::workbench::{Session, Workbench};
pub use completion::{Language, Source};

/// `r` or `python` for a notebook's language or a script's extension.
pub fn code_language(name: &str) -> Option<&'static str> {
    match name.to_ascii_lowercase().as_str() {
        "r" => Some("r"),
        "python" | "py" | "python3" => Some("python"),
        _ => None,
    }
}

/// The open notebook's running kernel: for Ark (R) and for kernels that
/// complete themselves.
fn sessions(wb: &Workbench, language: &str) -> (Option<String>, Option<String>) {
    let Session::Ready(session) = wb.session.get_untracked() else {
        return (None, None);
    };
    let kernel = wb
        .notebook
        .with_untracked(|n| {
            n.as_ref().and_then(|n| {
                wb.kernels
                    .with_untracked(|k| crate::notebook::pick_kernel(n, k))
            })
        })
        .unwrap_or_default();
    let lsp = (language == "r").then(|| session.clone());
    let kernel = (!kernel.to_ascii_lowercase().contains("ark")).then_some(session);
    (lsp, kernel)
}

/// Where code cell `id` sits in the open document: a notebook's cell, or
/// a script's one editor (whose kernel would be the Console's: until the
/// editor follows it, Ark has no session to serve an R script).
pub fn cell_source(wb: &Workbench, id: &str) -> Option<Source> {
    let project = wb.project_path()?;
    let nb = wb.notebook.get_untracked()?;
    let index = nb.cells.iter().position(|c| c.id == id)?;
    let main = nb.language.clone().unwrap_or_else(|| "r".into());
    let lang_of = |i: usize| nb.cell_language(i).unwrap_or(&main).to_string();
    // The cells of this cell's language ({python} chunks in an R document
    // are a document of their own).
    let language = code_language(&lang_of(index))?.to_string();
    let mut cell = None;
    let cells: Vec<(usize, String)> = nb
        .cells
        .iter()
        .enumerate()
        .filter(|(i, c)| {
            c.kind == CellKind::Code && code_language(&lang_of(*i)) == Some(language.as_str())
        })
        .map(|(i, c)| {
            if c.id == id {
                cell = Some(i);
            }
            (i, wb.source_text(&c.id).unwrap_or_else(|| c.source.clone()))
        })
        .collect();
    let (lsp_session, kernel_session) = sessions(wb, &language);
    let revision = wb.language.diagnostics.revision(&nb.path, &language);
    Some(Source {
        project,
        path: nb.path.clone(),
        language,
        script: nb.single_editor(),
        cells,
        cell: cell?,
        lsp_session,
        kernel_session,
        revision,
    })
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

/// Whether the open document is R or Python code (where Tab completes).
pub fn open_is_code(wb: &Workbench) -> bool {
    wb.notebook
        .with_untracked(|n| n.as_ref().and_then(|n| n.language.clone()))
        .is_some_and(|l| code_language(&l).is_some())
}
