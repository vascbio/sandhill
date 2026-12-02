//! QuPath in and out (`u-in`, `u-out`; questions 542 and 543): Bring from
//! QuPath… matches GeoJSON files to fields by their names and reads them
//! in (annotations become regions, detections become cells, a table joins
//! by Object ID); Save for QuPath… writes one GeoJSON per field to drag
//! onto the same image in QuPath. QuPath's project file is never read.

use std::collections::BTreeSet;

use nsh_core::prelude::*;
use sandhill_proto::ImageCheckStatus;

use super::super::areas::QuPathScope;
use super::super::words;
use super::corrections::{ask_row, panel};
use super::{Actions, Mark, Page, cell, mark_line, muted};
use crate::look;
use crate::quick::guided::reads::view::{scrolling_table, table_box, table_row};
use crate::quick::guided::view::{bold, column, row, t};
use crate::quick::view::{gp, line, pill, small_button};
use crate::welcome::widgets::Kind;

/// A path's last part.
fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// A field's name as the pages give it.
fn field_label(page: &Page, id: &str) -> String {
    page.imaging
        .fields
        .iter()
        .find(|f| f.id == id)
        .map_or_else(|| id.to_string(), |f| f.name.clone())
}

/// Bring from QuPath…'s card, once files are picked.
pub fn import_card(page: &Page, a: &Actions) -> Option<View> {
    let q = page.g.areas.qupath_in.as_ref()?;
    let p = gp();
    let close = a.cells.act(|wb| wb.images_qupath_close());
    let head = column()
        .gap(px(look::GAP_4))
        .child(
            row()
                .child(bold("Bring from QuPath".to_string()))
                .child(view().flex_1())
                .child(
                    small_button("Close", Kind::Plain, !q.busy, move || close())
                        .test_id("qupath-in-close"),
                ),
        )
        .child(muted(
            "GeoJSON exported from QuPath: annotations become regions and detections become cells, matched to a field by the image’s name. A measurement table joins by Object ID.",
        ));
    let mut v = column().gap(px(look::GAP_8)).child(head);

    const FILE: f32 = 240.0;
    const FIELD: f32 = 180.0;
    const STATE: f32 = 190.0;
    let heading = |s: &str| t(s.to_string()).font_weight(FontWeight::SEMIBOLD);
    let mut b = table_box().child(
        table_row(true, false)
            .child(cell(Some(FILE), heading("File")))
            .child(cell(Some(FIELD), heading("Field")))
            .child(cell(Some(STATE), heading(""))),
    );
    for (i, (path, field)) in q.files.iter().enumerate() {
        let (field_text, state) = match field {
            Some(f) if q.done.contains(f) => (field_label(page, f), "Brought in".to_string()),
            Some(f) => (field_label(page, f), "Matched".to_string()),
            None => ("—".to_string(), "No field by this name".to_string()),
        };
        let tone = if field.is_none() { p.warn } else { p.muted };
        b = b.child(
            table_row(false, i % 2 == 1)
                .child(cell(Some(FILE), t(file_name(path).to_string())))
                .child(cell(Some(FIELD), t(field_text)))
                .child(cell(Some(STATE), line(state, tone))),
        );
    }
    v = v.child(scrolling_table(b, FILE + FIELD + STATE));

    let table = match &q.table {
        Some(path) => format!(
            "Measurement table: {}, joined to the detections by Object ID.",
            file_name(path)
        ),
        None => "No measurement table picked: QuPath’s values aren’t kept.".to_string(),
    };
    v = v.child(muted(table));

    let exclude = q.exclude;
    let (regions, excluded) = (
        a.cells.act(|wb| wb.images_qupath_exclude(false)),
        a.cells.act(|wb| wb.images_qupath_exclude(true)),
    );
    v = v.child(
        row()
            .child(t("Annotations become"))
            .child(pill("Regions", !exclude, move || regions()).test_id("qupath-in-as-regions"))
            .child(
                pill("Excluded regions", exclude, move || excluded())
                    .test_id("qupath-in-as-excluded"),
            ),
    );

    for (path, _) in q.files.iter().filter(|(_, f)| f.is_none()) {
        let name = file_name(path);
        let stem = name.split('.').next().unwrap_or(name);
        v = v.child(mark_line(
            Mark::Warn,
            format!(
                "{name} names no field in this analysis: left out. Rename it as the field, or leave it ({stem})."
            ),
            false,
        ));
    }
    if let Some(err) = &q.error {
        v = v.child(mark_line(Mark::No, err.clone(), false));
    }
    v = v.child(muted(
        "QuPath’s project file (.qpdata) is never read: export GeoJSON from QuPath’s File → Export objects as GeoJSON. Nothing in your files changes.",
    ));

    let matched = q.files.iter().filter(|(_, f)| f.is_some()).count();
    let fields: BTreeSet<&String> = q.files.iter().filter_map(|(_, f)| f.as_ref()).collect();
    if q.busy {
        v = v.child(mark_line(
            Mark::Busy,
            format!(
                "Bringing in {} of {}…",
                count(q.done.len() + 1),
                count(matched)
            ),
            false,
        ));
    } else if !q.done.is_empty() {
        v = v.child(mark_line(
            Mark::Ok,
            format!("Brought in: {}.", words::n(q.done.len(), "field", "fields")),
            false,
        ));
    } else if matched > 0 {
        let cancel = a.cells.act(|wb| wb.images_qupath_close());
        let bring = a.cells.act(|wb| wb.images_qupath_import());
        look::on_escape({
            let cancel = cancel.clone();
            move || cancel()
        });
        v = v.child(ask_row(
            format!(
                "Bring {}’ regions and cells from QuPath?",
                words::n(fields.len(), "field", "fields")
            )
            .replace("1 field’", "1 field’s"),
            "Positive cells and the steps after it go out of date.",
            vec![
                small_button("Cancel", Kind::Plain, true, move || cancel())
                    .test_id("qupath-in-cancel"),
                small_button("Bring In", Kind::Primary, !page.sending(), move || bring())
                    .test_id("qupath-in-bring"),
            ],
        ));
    }
    Some(panel(v).test_id("qupath-in"))
}

/// The fields Save for QuPath… writes: all sample and control fields, or
/// those a quality check flagged.
pub fn export_fields(page: &Page, scope: QuPathScope) -> Vec<String> {
    let flagged: BTreeSet<&str> = page
        .imaging
        .quality
        .as_ref()
        .map(|q| {
            q.checks
                .iter()
                .filter(|c| c.status == ImageCheckStatus::Warning)
                .flat_map(|c| c.fields.iter().map(String::as_str))
                .collect()
        })
        .unwrap_or_default();
    page.imaging
        .fields
        .iter()
        .filter(|f| f.exclusion.is_none())
        .filter(|f| scope == QuPathScope::All || flagged.contains(f.id.as_str()))
        .map(|f| f.id.clone())
        .collect()
}

/// Save for QuPath…'s card.
pub fn export_card(page: &Page, a: &Actions) -> Option<View> {
    let out = page.g.areas.qupath_out.as_ref()?;
    let p = gp();
    let close = a.cells.act(|wb| wb.images_qupath_out(false));
    let mut v = column().gap(px(look::GAP_8)).child(
        column()
            .gap(px(look::GAP_4))
            .child(
                row()
                    .child(bold("Save for QuPath".to_string()))
                    .child(view().flex_1())
                    .child(
                        small_button("Close", Kind::Plain, !out.busy, move || close())
                            .test_id("qupath-out-close"),
                    ),
            )
            .child(muted(
                "One GeoJSON per field, to drag onto the same image in QuPath. Each cell carries its measurements, its markers and its Object ID.",
            )),
    );
    let all = export_fields(page, QuPathScope::All);
    let flagged = export_fields(page, QuPathScope::Flagged);
    let (to_all, to_flagged) = (
        a.cells.act(|wb| wb.images_qupath_scope(QuPathScope::All)),
        a.cells
            .act(|wb| wb.images_qupath_scope(QuPathScope::Flagged)),
    );
    v = v.child(
        row()
            .child(t("Fields"))
            .child(
                pill(
                    &format!("All {}", count(all.len())),
                    out.scope == QuPathScope::All,
                    move || to_all(),
                )
                .test_id("qupath-out-all"),
            )
            .child(
                pill(
                    &format!("Flagged ({})", count(flagged.len())),
                    out.scope == QuPathScope::Flagged,
                    move || to_flagged(),
                )
                .test_id("qupath-out-flagged"),
            ),
    );
    let fields = export_fields(page, out.scope);
    v = v
        .child(
            column()
                .gap(px(3.0))
                .child(t("Writes").font_weight(FontWeight::MEDIUM))
                .child(line(
                    format!(
                        "results/qupath/: {}, with cells, regions, excluded regions and vessels where they were measured",
                        words::n(fields.len(), "GeoJSON file", "GeoJSON files")
                    ),
                    p.muted,
                )),
        )
        .child(muted(
            "Classes are written as QuPath reads them, such as CD31: Positive. A cell fixed in QuPath and brought back keeps its Object ID, so the round trip shows exactly what changed.",
        ));
    if let Some(err) = &out.error {
        v = v.child(mark_line(Mark::No, err.clone(), false));
    }
    if out.busy {
        v = v.child(mark_line(
            Mark::Busy,
            format!(
                "Writing {} of {}…",
                count(out.written.len() + 1),
                count(fields.len())
            ),
            false,
        ));
    } else if !out.written.is_empty() {
        let folder = out
            .folder
            .clone()
            .unwrap_or_else(|| "results/qupath".into());
        v = v.child(mark_line(
            Mark::Ok,
            format!(
                "Written: {} in {folder}.",
                words::n(out.written.len(), "field", "fields")
            ),
            false,
        ));
    }
    let cancel = a.cells.act(|wb| wb.images_qupath_out(false));
    let save = {
        let fields = fields.clone();
        a.cells
            .act(move |wb| wb.images_qupath_export(fields.clone()))
    };
    v = v.child(
        row()
            .child(view().flex_1())
            .child(
                small_button("Cancel", Kind::Plain, !out.busy, move || cancel())
                    .test_id("qupath-out-cancel"),
            )
            .child(
                small_button(
                    "Save",
                    Kind::Primary,
                    !out.busy && !fields.is_empty(),
                    move || save(),
                )
                .test_id("qupath-out-save"),
            ),
    );
    Some(panel(v).test_id("qupath-out"))
}

fn count(n: usize) -> String {
    crate::quick::guided::count(n as u64)
}
