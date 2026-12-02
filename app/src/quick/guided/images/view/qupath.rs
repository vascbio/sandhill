//! QuPath in and out (`u-in`, `u-out`, `u-back`; questions 542 and 543):
//! Bring from QuPath… previews each GeoJSON file (`plan_image_qupath_import`:
//! the field its name matches, its regions, cells and classes), lets each
//! class become a region, an exclusion or nothing, and reads the files in;
//! the cells then come in as QuPath's detections or as fixes "in QuPath".
//! Save for QuPath… writes one GeoJSON per field and one cells.csv.
//! QuPath's project file is never read.

use std::collections::{BTreeMap, BTreeSet};

use nsh_core::prelude::*;
use sandhill_proto::ImageCheckStatus;

use super::super::area_facts;
use super::super::areas::{QUPATH_INTO, QuPathPreview, QuPathScope, class_default};
use super::super::words;
use super::corrections::{ask_row, panel};
use super::{Act, Actions, Mark, Page, cell, dropdown_with, mark_line, muted, number_cell};
use crate::look;
use crate::quick::guided::reads::view::{scrolling_table, table_box, table_row};
use crate::quick::guided::view::{bold, column, row, t};
use crate::quick::view::{gp, line, pill, small_button};
use crate::welcome::widgets::{Kind, checkbox};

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

fn count(n: u64) -> String {
    crate::quick::guided::count(n)
}

fn head(title: &str, lede: &str, close: Act, busy: bool, id: &str) -> View {
    column()
        .gap(px(look::GAP_4))
        .child(
            row()
                .child(bold(title.to_string()))
                .child(view().flex_1())
                .child(small_button("Close", Kind::Plain, !busy, move || close()).test_id(id)),
        )
        .child(muted(lede.to_string()))
}

/// What a file holds, from its preview.
fn holds(p: &QuPathPreview) -> String {
    let mut parts = Vec::new();
    if p.regions > 0 {
        parts.push(words::n(p.regions, "annotation", "annotations"));
    }
    if p.cells > 0 {
        let word = if p.cells == 1 {
            "detection"
        } else {
            "detections"
        };
        parts.push(format!("{} {word}", count(p.cells)));
    }
    if parts.is_empty() {
        "Nothing Sandhill reads".into()
    } else {
        parts.join(" · ")
    }
}

/// The previews read so far.
fn previews(q: &super::super::areas::QuPathIn) -> impl Iterator<Item = &QuPathPreview> {
    q.files
        .iter()
        .filter_map(|f| f.preview.as_ref()?.as_ref().ok())
}

/// Bring from QuPath…'s card, once files are picked.
pub fn import_card(page: &Page, a: &Actions) -> Option<View> {
    let q = page.g.areas.qupath_in.as_ref()?;
    let p = gp();
    let mut v = column().gap(px(look::GAP_8)).child(head(
        "Bring from QuPath",
        "GeoJSON exported from QuPath: annotations become regions and detections become cells, matched to a field by the image’s name. A measurement table joins by Object ID.",
        a.cells.act(|wb| wb.images_qupath_close()),
        q.busy,
        "qupath-in-close",
    ));

    // The files: each one's field and what it holds.
    const FILE: f32 = 230.0;
    const FIELD: f32 = 170.0;
    const HOLDS: f32 = 230.0;
    let heading = |s: &str| t(s.to_string()).font_weight(FontWeight::SEMIBOLD);
    let mut b = table_box().child(
        table_row(true, false)
            .child(cell(Some(FILE), heading("File")))
            .child(cell(Some(FIELD), heading("Field")))
            .child(cell(Some(HOLDS), heading("Holds"))),
    );
    let mut left_out = Vec::new();
    for (i, f) in q.files.iter().enumerate() {
        let (field, what, tone) = match &f.preview {
            None => (
                f.field
                    .as_deref()
                    .map_or("—".into(), |id| field_label(page, id)),
                "Reading…".to_string(),
                p.muted,
            ),
            Some(Ok(pr)) => {
                let what = if q.done.contains(&pr.field) {
                    format!("{} · brought in", holds(pr))
                } else {
                    holds(pr)
                };
                (field_label(page, &pr.field), what, p.muted)
            }
            Some(Err(err)) => {
                left_out.push((file_name(&f.path).to_string(), err.clone()));
                ("—".into(), "Left out".into(), p.warn)
            }
        };
        b = b.child(
            table_row(false, i % 2 == 1)
                .child(cell(Some(FILE), t(file_name(&f.path).to_string())))
                .child(cell(Some(FIELD), t(field)))
                .child(cell(Some(HOLDS), line(what, tone))),
        );
    }
    v = v.child(scrolling_table(b, FILE + FIELD + HOLDS));

    // QuPath's classes, from every file, and what each becomes.
    let mut classes: BTreeMap<String, (u64, u64)> = BTreeMap::new();
    for pr in previews(q) {
        for (c, (an, ce)) in &pr.classes {
            let e = classes.entry(c.clone()).or_default();
            e.0 += an;
            e.1 += ce;
        }
    }
    if !classes.is_empty() {
        v = v.child(
            row()
                .child(t("QuPath’s classes").font_weight(FontWeight::MEDIUM))
                .child(view().flex_1())
                .child(line("From the files; change what each becomes.", p.muted)),
        );
        const CLASS: f32 = 170.0;
        const BECOMES: f32 = 200.0;
        const OBJECTS: f32 = 90.0;
        let mut b = table_box().child(
            table_row(true, false)
                .child(cell(Some(CLASS), heading("Class in QuPath")))
                .child(cell(Some(BECOMES), heading("Becomes")))
                .child(number_cell(OBJECTS, "Objects")),
        );
        let names: BTreeSet<String> = q
            .classes
            .values()
            .cloned()
            .chain(classes.keys().map(|c| class_default(c)))
            .chain(
                area_facts::regions(page.analysis)
                    .into_iter()
                    .map(|r| r.name),
            )
            .filter(|n| !n.is_empty() && n != "Excluded")
            .collect();
        for (i, (class, (annotations, cells))) in classes.iter().enumerate() {
            let shown = if class.is_empty() { "No class" } else { class };
            let becomes: View = if *annotations == 0 {
                view().child(line("Kept as a column", p.muted))
            } else {
                let now = q
                    .classes
                    .get(class)
                    .cloned()
                    .unwrap_or_else(|| class_default(class));
                let value = match now.as_str() {
                    "" => "Left out".to_string(),
                    "Excluded" => "Excluded".to_string(),
                    n => format!("Region: {n}"),
                };
                let item = |label: String, to: String| -> Option<(String, bool, Act)> {
                    let on = to == now;
                    let class = class.clone();
                    let set = a.cells.act(move |wb| {
                        wb.images_qupath_class(class.clone(), to.clone());
                    });
                    Some((label, on, set))
                };
                let mut items: Vec<_> = names
                    .iter()
                    .map(|n| item(format!("Region: {n}"), n.clone()))
                    .collect();
                items.push(None);
                items.push(item("Excluded".into(), "Excluded".into()));
                items.push(item("Left out".into(), String::new()));
                dropdown_with(&value, 180.0, "qupath-class", items)
            };
            b = b.child(
                table_row(false, i % 2 == 1)
                    .child(cell(Some(CLASS), t(shown.to_string())))
                    .child(cell(Some(BECOMES), becomes))
                    .child(number_cell(OBJECTS, count(annotations + cells))),
            );
        }
        v = v.child(scrolling_table(b, CLASS + BECOMES + OBJECTS));
    }

    let joined: u64 = previews(q).map(|p| p.joined).sum();
    let detections: u64 = previews(q).map(|p| p.cells).sum();
    v = v.child(muted(match &q.table {
        Some(path) => format!(
            "Measurement table: {}, joined to the detections by Object ID; {} of {} matched.",
            file_name(path),
            count(joined),
            count(detections)
        ),
        None => "No measurement table picked: QuPath’s values aren’t kept.".to_string(),
    }));
    let set_exclude = a.cells.with(|wb, on: bool| wb.images_qupath_exclude(on));
    v = v.child(
        row().child(
            checkbox(
                q.exclude,
                "Bring every annotation in as an excluded region",
                move |on| set_exclude(on),
            )
            .test_id("qupath-in-exclude"),
        ),
    );
    for (name, err) in &left_out {
        v = v.child(mark_line(
            Mark::Warn,
            format!("{name}: {err} Left out; rename it as the field, or leave it."),
            false,
        ));
    }
    if let Some(err) = &q.error {
        v = v.child(mark_line(Mark::No, err.clone(), false));
    }
    v = v.child(muted(
        "QuPath’s project file (.qpdata) is never read: export GeoJSON from QuPath’s File → Export objects as GeoJSON. Nothing in your files changes.",
    ));

    let fields: BTreeSet<&String> = previews(q).map(|p| &p.field).collect();
    if q.previewing {
        v = v.child(mark_line(Mark::Busy, "Reading the files…", false));
    } else if q.busy && q.done.len() < fields.len() {
        v = v.child(mark_line(
            Mark::Busy,
            format!(
                "Bringing in {} of {}…",
                count(q.done.len() as u64 + 1),
                count(fields.len() as u64)
            ),
            false,
        ));
    } else if !q.done.is_empty() {
        v = v
            .child(mark_line(
                Mark::Ok,
                format!("Brought in: {}.", words::n(q.done.len(), "field", "fields")),
                false,
            ))
            .child(cells_choice(page, a, detections));
    } else if !fields.is_empty() {
        let cancel = a.cells.act(|wb| wb.images_qupath_close());
        let bring = a.cells.act(|wb| wb.images_qupath_import());
        let question = if fields.len() == 1 {
            "Bring 1 field’s regions and cells from QuPath?".to_string()
        } else {
            format!(
                "Bring {} fields’ regions and cells from QuPath?",
                count(fields.len() as u64)
            )
        };
        v = v.child(ask_row(
            question,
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

/// After Bring In: QuPath's detections as the cells (`qpCells`), or the
/// changes made in QuPath as fixes on cells already found (`qpBack`).
fn cells_choice(page: &Page, a: &Actions, detections: u64) -> View {
    let q = page.g.areas.qupath_in.as_ref();
    let applied = q.map_or(0, |q| q.applied.len());
    if applied > 0 {
        return mark_line(
            Mark::Ok,
            format!(
                "QuPath’s cells applied in {}: changes show as fixes “in QuPath” in Check the cells, with yours.",
                words::n(applied, "field", "fields")
            ),
            false,
        );
    }
    if detections == 0 {
        return view().child(muted(
            "No detections in these files: only the regions came in.",
        ));
    }
    let found = super::super::facts::find(page.analysis).full.is_some();
    let busy = q.is_some_and(|q| q.busy) || page.sending();
    let (words_, label, id, use_detections) = if found {
        (
            "Cells changed in QuPath come back as fixes, matched by Object ID.".to_string(),
            "Bring Back the Changes",
            "qupath-in-apply",
            false,
        )
    } else {
        (
            format!(
                "Use QuPath’s {} detections as the cells: brightness is measured again here, inside their outlines.",
                count(detections)
            ),
            "Use QuPath’s Cells",
            "qupath-in-use-cells",
            true,
        )
    };
    let apply = a
        .cells
        .act(move |wb| wb.images_qupath_apply(use_detections));
    row()
        .child(t(words_).flex_1().min_w(px(0.0)))
        .child(small_button(label, Kind::Primary, !busy, move || apply()).test_id(id))
}

/// Region fixes brought back from QuPath, each with Take Back
/// (`undo_image_qupath_region`; a region's newer edit first).
pub fn region_fixes(page: &Page, a: &Actions) -> Option<View> {
    let fixes = area_facts::qupath_region_fixes(page.analysis);
    if fixes.is_empty() {
        return None;
    }
    let p = gp();
    const FIX: f32 = 130.0;
    const FIELD: f32 = 170.0;
    const WHAT: f32 = 160.0;
    const MADE: f32 = 90.0;
    const BUTTON: f32 = 110.0;
    let heading = |s: &str| t(s.to_string()).font_weight(FontWeight::SEMIBOLD);
    let mut b = table_box().child(
        table_row(true, false)
            .child(cell(Some(FIX), heading("Fix")))
            .child(cell(Some(FIELD), heading("Field")))
            .child(cell(Some(WHAT), heading("What")))
            .child(cell(Some(MADE), heading("Made")))
            .child(cell(Some(BUTTON), heading(""))),
    );
    // The newest fix of each region: only it can be taken back.
    let newest: BTreeMap<String, String> = fixes
        .iter()
        .filter_map(|f| {
            let region = f["after"]["id"]
                .as_str()
                .or_else(|| f["before"]["id"].as_str())?;
            Some((region.to_string(), f["id"].as_str()?.to_string()))
        })
        .collect();
    for (i, f) in fixes.iter().enumerate().rev() {
        let id = f["id"].as_str().unwrap_or_default().to_string();
        let (before, after) = (&f["before"], &f["after"]);
        let kind = match (before.is_null(), after.is_null()) {
            (true, false) => "Region added",
            (false, true) => "Region removed",
            _ => "Region reshaped",
        };
        let region = if after.is_null() { before } else { after };
        let field = region["field"].as_str().unwrap_or_default();
        let name = region["name"].as_str().unwrap_or("A region").to_string();
        let last = newest.get(region["id"].as_str().unwrap_or_default()) == Some(&id);
        let undo = a
            .cells
            .act(move |wb| wb.images_qupath_undo_region(id.clone()));
        b = b.child(
            table_row(false, i % 2 == 1)
                .child(cell(Some(FIX), t(kind)))
                .child(cell(Some(FIELD), t(field_label(page, field))))
                .child(cell(Some(WHAT), t(name)))
                .child(cell(Some(MADE), line("in QuPath", p.muted)))
                .child(cell(
                    Some(BUTTON),
                    small_button(
                        "Take Back",
                        Kind::Plain,
                        last && !page.sending(),
                        move || undo(),
                    )
                    .tooltip(look::tip(if last {
                        "Takes this change back"
                    } else {
                        "Take back the newer change to this region first"
                    }))
                    .test_id("qupath-region-undo"),
                )),
        );
    }
    Some(
        column()
            .gap(px(look::GAP_4))
            .child(t("Brought back from QuPath").font_weight(FontWeight::MEDIUM))
            .child(muted(
                "Changes made in QuPath came back as fixes. Take Back undoes one; a region’s newer change goes first.",
            ))
            .child(scrolling_table(b, FIX + FIELD + WHAT + MADE + BUTTON)),
    )
}

/// The fields Save for QuPath… writes: every field still in, those a
/// quality check flagged, or the one the image view showed last.
pub fn export_fields(page: &Page, scope: QuPathScope, this: Option<&str>) -> Vec<String> {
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
        .filter(|f| match scope {
            QuPathScope::All => true,
            QuPathScope::Flagged => flagged.contains(f.id.as_str()),
            QuPathScope::This => this == Some(f.id.as_str()),
        })
        .map(|f| f.id.clone())
        .collect()
}

/// The regions Save for QuPath writes for `fields`, as the record has them.
fn regions_written(page: &Page, fields: &[String], include: &Include) -> u64 {
    let shown: BTreeSet<&str> = fields.iter().map(String::as_str).collect();
    area_facts::regions(page.analysis)
        .iter()
        .filter(|r| shown.contains(r.field.as_str()))
        .filter(|r| {
            if r.exclude {
                include.exclusions
            } else {
                include.regions
            }
        })
        .count() as u64
}

/// Save for QuPath's Writes line: the files, first to last, and what is
/// in them. The daemon's count when it has made one; else the files and
/// the regions the record has (`regions`).
pub fn writes_line(
    fields: usize,
    include: &Include,
    into: &str,
    plan: Option<&super::super::areas::QuPathPlan>,
    regions: u64,
) -> String {
    let into = if into.ends_with('/') {
        into.to_string()
    } else {
        format!("{into}/")
    };
    let mut parts = vec![words::n(
        plan.map_or(fields, |p| p.files.len()),
        "file",
        "files",
    )];
    let mut add = |on: bool, n: Option<u64>, one: &str, many: &str| {
        if let Some(n) = n.filter(|_| on) {
            parts.push(format!("{} {}", count(n), if n == 1 { one } else { many }));
        }
    };
    let regions = plan.and_then(|p| p.regions).or(Some(regions));
    add(include.cells, plan.and_then(|p| p.cells), "cell", "cells");
    add(
        include.regions || include.exclusions,
        regions,
        "region",
        "regions",
    );
    add(
        include.vessels,
        plan.and_then(|p| p.vessels),
        "vessel",
        "vessels",
    );
    let files = match plan.map(|p| p.files.as_slice()) {
        Some([one]) => format!("{into}{one}"),
        Some([first, .., last]) => format!("{into}{first} … {last}"),
        _ => into.clone(),
    };
    format!("{files}: {}", parts.join(", "))
}

type Include = sandhill_proto::ImageQuPathExport;

/// Save for QuPath…'s card.
pub fn export_card(page: &Page, a: &Actions) -> Option<View> {
    let out = page.g.areas.qupath_out.as_ref()?;
    let p = gp();
    // A vessels-only analysis found no cells: nothing about cells is offered.
    let has_cells = area_facts::qupath_export_defaults(page.analysis).cells;
    let lede = if has_cells {
        "One GeoJSON per field, to drag onto the same image in QuPath. Each cell carries its measurements, its markers and its Object ID."
    } else {
        "One GeoJSON per field, to drag onto the same image in QuPath. Each vessel and region carries its Object ID."
    };
    let mut v = column().gap(px(look::GAP_8)).child(head(
        "Save for QuPath",
        lede,
        a.cells.act(|wb| wb.images_qupath_out(false)),
        out.busy,
        "qupath-out-close",
    ));
    let this = out.this_field.as_deref();
    let all = export_fields(page, QuPathScope::All, this);
    let flagged = export_fields(page, QuPathScope::Flagged, this);
    let (to_all, to_flagged, to_this) = (
        a.cells.act(|wb| wb.images_qupath_scope(QuPathScope::All)),
        a.cells
            .act(|wb| wb.images_qupath_scope(QuPathScope::Flagged)),
        a.cells.act(|wb| wb.images_qupath_scope(QuPathScope::This)),
    );
    let label = |s: &str| t(s.to_string()).w(px(90.0)).flex_none();
    v = v.child(
        row()
            .child(label("Fields"))
            .child(
                pill(
                    &format!("All {}", count(all.len() as u64)),
                    out.scope == QuPathScope::All,
                    move || to_all(),
                )
                .test_id("qupath-out-all"),
            )
            .child(
                pill(
                    &format!("Flagged ({})", count(flagged.len() as u64)),
                    out.scope == QuPathScope::Flagged,
                    move || to_flagged(),
                )
                .test_id("qupath-out-flagged"),
            )
            // The field the image view showed last; none shown, none offered.
            .children(this.filter(|f| all.iter().any(|x| x == f)).map(|f| {
                pill("This field", out.scope == QuPathScope::This, move || {
                    to_this()
                })
                .tooltip(look::tip(&words::field_place(page.imaging, f)))
                .test_id("qupath-out-this")
            })),
    );
    let inc = out.include.clone();
    let tick = |on: bool, text: &str, id: &'static str, f: fn(&mut Include, bool)| {
        let set = a
            .cells
            .with(move |wb, on: bool| wb.images_qupath_include(|i| f(i, on)));
        checkbox(on, text, move |on| set(on)).test_id(id)
    };
    v = v.child(
        row()
            .child(label("Include"))
            .children(
                has_cells
                    .then(|| tick(inc.cells, "Cells", "qupath-out-cells", |i, on| i.cells = on)),
            )
            .child(tick(
                inc.regions,
                "Regions",
                "qupath-out-regions",
                |i, on| i.regions = on,
            ))
            .child(tick(
                inc.exclusions,
                "Excluded regions",
                "qupath-out-exclusions",
                |i, on| i.exclusions = on,
            ))
            .child(tick(
                inc.vessels,
                "Vessels",
                "qupath-out-vessels",
                |i, on| i.vessels = on,
            )),
    );
    let (as_detections, as_annotations) = (
        a.cells
            .act(|wb| wb.images_qupath_include(|i| i.cells_as_annotations = false)),
        a.cells
            .act(|wb| wb.images_qupath_include(|i| i.cells_as_annotations = true)),
    );
    let fields = export_fields(page, out.scope, this);
    let cells_out = has_cells && inc.cells;
    let into = out
        .into
        .map(|s| s.get())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| QUPATH_INTO.to_string());
    let into = into.trim().to_string();
    let csv = format!("{}/cells.csv", into.trim_end_matches('/'));
    let shown = Include {
        cells: cells_out,
        ..inc.clone()
    };
    let writes = writes_line(
        fields.len(),
        &shown,
        &into,
        out.plan.as_ref(),
        regions_written(page, &fields, &shown),
    );
    v = v
        .children(cells_out.then(|| {
            row()
                .child(label("Cells as"))
                .child(
                    pill("Detections", !inc.cells_as_annotations, move || {
                        as_detections()
                    })
                    .test_id("qupath-out-detections"),
                )
                .child(
                    pill("Annotations", inc.cells_as_annotations, move || {
                        as_annotations()
                    })
                    .test_id("qupath-out-annotations"),
                )
                .child(line("Detections are QuPath’s cells.", p.muted))
        }))
        .child(
            row().child(label("Into")).child(match out.into {
                Some(into) => view().child(
                    crate::quick::view::field(into, QUPATH_INTO)
                        .w(px(210.0))
                        .test_id("qupath-out-into"),
                ),
                None => view().child(line(QUPATH_INTO, p.muted)),
            }),
        )
        .child(
            column()
                .gap(px(3.0))
                .child(t("Writes").font_weight(FontWeight::MEDIUM))
                .child(line(writes, p.muted).test_id("qupath-out-writes"))
                .children(cells_out.then(|| {
                    line(
                        format!("{csv}: one row per cell, with the same Object IDs"),
                        p.muted,
                    )
                })),
        )
        .child(muted(if cells_out {
            "Classes are written as QuPath reads them, such as CD31: Positive. A cell fixed in QuPath and brought back keeps its Object ID, so the round trip shows exactly what changed."
        } else {
            "Vessels are written as annotations of the class Vessel, each with its Object ID."
        }));
    if let Some(err) = &out.error {
        v = v.child(mark_line(Mark::No, err.clone(), false));
    }
    if out.busy {
        v = v.child(mark_line(
            Mark::Busy,
            format!("Writing {}…", words::n(fields.len(), "field", "fields")),
            false,
        ));
    } else if !out.written.is_empty() {
        let cells = match (out.cells, &out.cells_table) {
            (Some(n), Some(table)) if n > 0 => format!("; {} cells in {table}", count(n)),
            _ => String::new(),
        };
        v = v.child(mark_line(
            Mark::Ok,
            format!(
                "Written: {}{cells}.",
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

#[cfg(test)]
mod tests {
    use super::super::super::areas::QuPathPreview;
    use super::*;

    #[test]
    fn a_preview_reads_its_classes_and_counts() {
        let v = serde_json::json!({
            "field": "f1",
            "regions": [{"id": "a"}, {"id": "b"}],
            "cells": 4102,
            "joined": 4100,
            "classes": {"Tumor": {"annotations": 2, "cells": 0}, "Positive": {"annotations": 0, "cells": 611}}
        });
        let p = QuPathPreview::read(&v);
        assert_eq!(p.field, "f1");
        assert_eq!(p.regions, 2);
        assert_eq!(p.cells, 4102);
        assert_eq!(p.classes["Positive"], (0, 611));
        assert_eq!(holds(&p), "2 annotations · 4,102 detections");
        assert_eq!(class_default("Tumor"), "Tumour");
        assert_eq!(class_default("Ignore*"), "Excluded");
        assert_eq!(class_default("Necrosis"), "Necrosis");
    }

    #[test]
    fn writes_names_the_files_and_what_is_in_them() {
        let include = Include {
            cells: true,
            regions: true,
            exclusions: true,
            vessels: true,
            cells_as_annotations: false,
        };
        // Before the daemon counts: the files and the record's regions.
        assert_eq!(
            writes_line(76, &include, "results/qupath", None, 76),
            "results/qupath/: 76 files, 76 regions"
        );
        let plan = super::super::super::areas::QuPathPlan {
            files: vec![
                "P01_T_field01.geojson".into(),
                "P06_T_field06.geojson".into(),
            ],
            cells: Some(48_210),
            regions: Some(76),
            vessels: Some(1_203),
        };
        assert_eq!(
            writes_line(76, &include, "results/qupath/", Some(&plan), 0),
            "results/qupath/P01_T_field01.geojson … P06_T_field06.geojson: 2 files, 48,210 cells, 76 regions, 1,203 vessels"
        );
        let none = Include {
            vessels: false,
            cells: false,
            ..include
        };
        assert_eq!(
            writes_line(1, &none, "out", Some(&plan), 0),
            "out/P01_T_field01.geojson … P06_T_field06.geojson: 2 files, 76 regions"
        );
    }
}
