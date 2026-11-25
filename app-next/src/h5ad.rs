//! `.h5ad` files (Juanjose, 2026-11-18; `docs/decisions/files.md`): a
//! read-only AnnData summary on this Mac or a server, read by the daemon
//! without starting a kernel or loading the expression matrix. It shows
//! the matrix's storage and size, the layers, the first 50 rows of obs
//! and var, and what else the file holds; Load into Python opens the
//! AnnData import with the file chosen. Today's `app/src/editor/h5ad.rs`.

use nsh_core::prelude::*;
use sandhill_proto::{
    Call, H5adColumnKind, H5adMatrix, H5adStorage, H5adSummary, H5adTable, SessionStatus,
};

use crate::look::{self, palette};
use crate::notebook::html_table::Table;
use crate::workbench::Workbench;

/// The open `.h5ad` file, and how its reading went.
#[derive(Clone, PartialEq)]
pub struct H5adDoc {
    pub rel: String,
    pub path: String,
    pub state: H5adState,
}

#[derive(Clone, PartialEq)]
pub enum H5adState {
    Loading,
    Failed(String),
    Ready(Box<H5adSummary>),
}

pub fn is_h5ad(path: &str) -> bool {
    path.to_ascii_lowercase().ends_with(".h5ad")
}

/// Opens `path` (`rel` in the project) as its summary, asked of the daemon.
pub fn open(wb: &Workbench, rel: String, path: String) {
    let Some(daemon) = wb.daemon() else {
        return;
    };
    batch(|| {
        wb.close_notebook();
        wb.open_file.set(Some(rel.clone()));
        wb.h5ad.set(Some(H5adDoc {
            rel: rel.clone(),
            path: path.clone(),
            state: H5adState::Loading,
        }));
    });
    let wb2 = wb.clone();
    wb.task(async move {
        let read = daemon
            .call::<H5adSummary>(Call::DescribeH5ad { path: path.clone() })
            .await;
        if wb2
            .open_file
            .with_untracked(|f| f.as_deref() != Some(rel.as_str()))
        {
            return;
        }
        let state = match read {
            Ok(summary) => H5adState::Ready(Box::new(summary)),
            Err(err) => H5adState::Failed(format!("Could not preview this .h5ad: {err:#}")),
        };
        wb2.h5ad.update(|doc| {
            if let Some(doc) = doc.as_mut().filter(|d| d.rel == rel) {
                doc.state = state;
            }
        });
    });
}

/// The action row's part: "AnnData · Read only", then Load into Python….
pub fn toolbar(wb: &Workbench) -> View {
    let p = palette();
    let load = wb.clone();
    view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_8))
        .px(px(look::GAP_8))
        .child(
            text("AnnData · Read only")
                .text_size(move || px(look::small()))
                .text_color(p.muted),
        )
        .child(
            crate::viewers::bar_button(Some("data.import"), "Load into Python…")
                .test_id("load-h5ad")
                .on_press(move || load_into_python(&load)),
        )
}

/// The AnnData import with the file chosen, in the Console's Python
/// session, else the project's only one (today's `open_h5ad_import`).
pub fn load_into_python(wb: &Workbench) {
    let Some(path) = wb
        .h5ad
        .with_untracked(|d| d.as_ref().map(|d| d.path.clone()))
    else {
        return;
    };
    let console = &wb.bottom.console;
    let session = console
        .kernel()
        .filter(|(_, language)| language.eq_ignore_ascii_case("python"))
        .and_then(|(id, _)| console.session_info(&id))
        .filter(|s| s.status == SessionStatus::Running);
    crate::panes::import::open_import(wb, path, session);
}

/// The summary, scrolling.
pub fn summary(wb: &Workbench) -> AnyElement {
    let p = palette();
    let doc = wb.h5ad;
    dynamic(move || {
        let Some(doc) = doc.get() else {
            return view().into_element();
        };
        match doc.state {
            H5adState::Loading => view()
                .p(px(16.0))
                .child(text("Reading AnnData summary…").text_color(p.muted))
                .into_element(),
            H5adState::Failed(err) => view()
                .p(px(16.0))
                .child(text(err).text_color(p.err).select_text())
                .into_element(),
            H5adState::Ready(summary) => scroll()
                .flex_1()
                .test_id("h5ad")
                .child(summary_view(*summary))
                .into_element(),
        }
    })
    .into_element()
}

fn summary_view(summary: H5adSummary) -> View {
    let H5adSummary {
        n_obs,
        n_vars,
        x,
        layers,
        obs,
        var,
        obsm,
        varm,
        obsp,
        varp,
        uns,
        raw_n_vars,
    } = summary;
    let mut other = Vec::new();
    for (label, entries) in [("varm", varm), ("obsp", obsp), ("varp", varp)] {
        if !entries.is_empty() {
            other.push((
                label.to_string(),
                entries
                    .into_iter()
                    .map(|(key, dims)| format!("{key} ({})", shape(&dims)))
                    .collect::<Vec<_>>()
                    .join(", "),
            ));
        }
    }
    if !uns.is_empty() {
        other.push(("uns".into(), uns.join(", ")));
    }
    other.push((
        "raw".into(),
        raw_n_vars.map_or_else(
            || "Not present".into(),
            |n| format!("Present · {} genes", number(n)),
        ),
    ));
    let layers: Vec<(String, String)> = layers
        .into_iter()
        .map(|(name, value)| (name, matrix(&value)))
        .collect();
    let embeddings: Vec<(String, String)> = obsm
        .into_iter()
        .map(|(name, dims)| (name, shape(&dims)))
        .collect();
    view()
        .px(px(24.0))
        .py(px(16.0))
        .gap(px(18.0))
        .child(
            section("Size")
                .child(line(format!(
                    "{} cells × {} genes",
                    number(n_obs),
                    number(n_vars)
                )))
                .child(detail(
                    "X".into(),
                    x.map_or_else(|| "Not present".into(), |x| matrix(&x)),
                )),
        )
        .child(section("Layers").child(details(layers)))
        .child(section("Embeddings (obsm)").child(details(embeddings)))
        .child(section("Also inside").child(details(other)))
        .child(table_preview("Cell table (obs)", obs, n_obs))
        .child(table_preview("Gene table (var)", var, n_vars))
}

fn section(label: &str) -> View {
    view().gap(px(6.0)).child(
        text(label.to_string())
            .text_size(move || px(look::small()))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(palette().muted),
    )
}

fn line(value: String) -> View {
    view().child(text(value).text_color(palette().text).select_text())
}

fn detail(name: String, description: String) -> View {
    let p = palette();
    view()
        .flex_row()
        .gap(px(look::GAP_8))
        .child(
            text(name)
                .font_family(look::mono_family)
                .text_size(move || px(look::small()))
                .text_color(p.text)
                .flex_none()
                .select_text(),
        )
        .child(
            text(description)
                .text_size(move || px(look::small()))
                .text_color(p.muted)
                .flex_1()
                .min_w(px(0.0))
                .select_text(),
        )
}

fn details(entries: Vec<(String, String)>) -> View {
    if entries.is_empty() {
        return view().child(
            text("None")
                .text_size(move || px(look::small()))
                .text_color(palette().muted),
        );
    }
    let mut list = view().gap(px(3.0));
    for (name, description) in entries {
        list = list.child(detail(name, description));
    }
    list
}

/// A table's columns and kinds, its caption, and its first rows.
fn table_preview(label: &str, table: H5adTable, nrows: u64) -> View {
    let H5adTable {
        index_name,
        index,
        columns,
        column_count,
    } = table;
    let mut schema = Vec::with_capacity(columns.len());
    let mut headers = Vec::with_capacity(columns.len() + 1);
    headers.push(index_name);
    let mut rows: Vec<Vec<String>> = index.into_iter().map(|value| vec![value]).collect();
    for column in columns {
        schema.push((column.name.clone(), kind(column.kind)));
        headers.push(column.name);
        for (row, value) in rows.iter_mut().zip(column.values) {
            row.push(value);
        }
    }
    let mut caption = format!("{} of {} rows", rows.len(), number(nrows));
    if schema.len() as u64 != column_count {
        caption.push_str(&format!(
            " · {} of {} columns",
            schema.len(),
            number(column_count)
        ));
    }
    let mut part = section(label);
    if !schema.is_empty() {
        part = part.child(details(schema));
    }
    part.child(
        crate::cells::output_table(Table {
            columns: headers,
            rows,
            caption: Some(caption),
        })
        .into_element(),
    )
}

fn number(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

fn shape(dims: &[u64]) -> String {
    dims.iter()
        .map(|&n| number(n))
        .collect::<Vec<_>>()
        .join(" × ")
}

fn matrix(matrix: &H5adMatrix) -> String {
    let (storage, nnz, share) = match matrix.storage {
        H5adStorage::Dense => return format!("Dense · {}", matrix.dtype),
        H5adStorage::Csr { nnz, share } => ("CSR", nnz, share),
        H5adStorage::Csc { nnz, share } => ("CSC", nnz, share),
    };
    format!(
        "Sparse ({storage}) · {} · {}% non-zero ({} stored value{})",
        matrix.dtype,
        percent(share),
        number(nnz),
        if nnz == 1 { "" } else { "s" }
    )
}

/// A share as a percentage with two significant digits below 1%
/// ("0.82", "0.0031"), one decimal below 10% and none above.
fn percent(share: f64) -> String {
    let p = share * 100.;
    if p <= 0. || !p.is_finite() {
        return "0".into();
    }
    let decimals = if p >= 10. {
        0
    } else if p >= 1. {
        1
    } else {
        ((1. - p.log10().floor()) as usize).min(6)
    };
    format!("{p:.decimals$}")
}

fn kind(kind: H5adColumnKind) -> String {
    match kind {
        H5adColumnKind::Number { dtype } => format!("Number ({dtype})"),
        H5adColumnKind::Bool => "Bool".into(),
        H5adColumnKind::Text => "Text".into(),
        H5adColumnKind::Category { count, examples } => {
            let mut text = format!("Category ({})", number(count));
            if !examples.is_empty() {
                text.push_str(": ");
                text.push_str(&examples.join(", "));
                if count > examples.len() as u64 {
                    text.push_str(", …");
                }
            }
            text
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{number, percent};

    #[test]
    fn numbers_and_shares_read_as_today() {
        assert_eq!(number(2638), "2,638");
        assert_eq!(number(1_000_000), "1,000,000");
        assert_eq!(number(12), "12");
        assert_eq!(percent(0.0082), "0.82");
        assert_eq!(percent(0.000031), "0.0031");
        assert_eq!(percent(0.051), "5.1");
        assert_eq!(percent(0.5), "50");
        assert_eq!(percent(0.0), "0");
    }
}
