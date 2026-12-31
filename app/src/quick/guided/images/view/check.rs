//! Check the cells (drawn as `k-page`, `k-hand`, `k-hand2`, `k-bleed`,
//! `k-auto` and `k-findagain`; questions 507 to 511): one page of checks,
//! each with what it found and what can be done, then the check sheet of
//! patches from every sample with their outlines. Count a Few by Hand hides
//! Sandhill's outlines while clicking (question 509); bleed-through without
//! single-stained controls is a warning carried to every result it touches
//! (question 510); the autofluorescence switch is Image quality's
//! (question 511). The fixes themselves are made in the image view.

use std::cell::Cell;
use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_proto::{CellPatch, GuidedStepId, ImageRole};

use super::super::cells::CheckDetail;
use super::super::cells_words as cw;
use super::super::facts::{self, Bleed, CellRun, CheckFacts};
use super::super::words;
use super::find::{find_again_bar, low_fields};
use super::{Actions, Mark, Page, WIDE, bar, mark, muted, tile, toggle};
use crate::images::outlines::OutlineSpec;
use crate::look;
use crate::quick::guided::count;
use crate::quick::guided::fitted::{Fitted, col, said};
use crate::quick::guided::reads::view::{table_box, table_row, title, top};
use crate::quick::guided::view::{bold, column, prose, row, t};
use crate::quick::view::{gp, line, red_button, small_button};
use crate::welcome::widgets::Kind;

pub const CHECK_PROSE: &str = "Look at the outlines before anything is measured: a check sheet of random patches from every sample, the outlines on every field, and fixes that go into the record and the report.";

/// A check's row: its mark, its name, what it found, its buttons.
fn check_row(
    kind: Mark,
    name: &str,
    found: View,
    buttons: Vec<View>,
    first: bool,
    id: &str,
) -> View {
    let p = gp();
    let mut b = view()
        .flex_row()
        .flex_none()
        .gap(px(look::GAP_6))
        .items_center()
        .justify_end();
    for button in buttons {
        b = b.child(button);
    }
    let r = view()
        .flex_row()
        .items_start()
        .gap(px(look::GAP_8))
        .px(px(look::GAP_8 + 2.0))
        .py(px(look::GAP_6 + 1.0))
        .test_id(id)
        .child(
            view()
                .w(px(18.0))
                .flex_none()
                .mt(px(look::GAP_2))
                .child(mark(kind)),
        )
        .child(
            view()
                .w(px(170.0))
                .flex_none()
                .child(t(name.to_string()).font_weight(FontWeight::SEMIBOLD)),
        )
        .child(found.flex_1().min_w(px(0.0)))
        .child(b);
    if first {
        r
    } else {
        r.border_t(px(look::HAIRLINE)).border_t_color(p.line)
    }
}

/// The sample fields' cells, and their median a field.
fn found_counts(page: &Page, run: &CellRun) -> (u64, usize, u64) {
    let sample: Vec<u64> = run
        .fields
        .iter()
        .filter(|f| {
            page.imaging
                .fields
                .iter()
                .any(|x| x.id == f.field && x.role == ImageRole::Sample)
        })
        .map(|f| u64::from(f.cells))
        .collect();
    let total = sample.iter().sum();
    let n = sample.len();
    (total, n, cw::median(&mut sample.clone()))
}

/// "14 cells removed, 2 merged, 1 split, 1 drawn".
pub fn fixes_line(check: &CheckFacts) -> Option<String> {
    let mut kinds = [0_usize; 4];
    for fix in check.corrections.values().flatten() {
        match fix["kind"].as_str() {
            Some("remove") => kinds[0] += 1,
            Some("merge") => kinds[1] += 1,
            Some("split") => kinds[2] += 1,
            Some("draw") => kinds[3] += 1,
            _ => {}
        }
    }
    let [removed, merged, split, drawn] = kinds;
    let mut parts = Vec::new();
    if removed > 0 {
        parts.push(format!("{} removed", words::n(removed, "cell", "cells")));
    }
    for (n, what) in [(merged, "merged"), (split, "split"), (drawn, "drawn")] {
        if n > 0 {
            parts.push(if parts.is_empty() {
                format!("{} {what}", words::n(n, "cell", "cells"))
            } else {
                format!("{n} {what}")
            });
        }
    }
    (!parts.is_empty()).then(|| parts.join(", "))
}

/// The pairs' sentence: "DAPI and CD31 rise and fall together in every
/// sample (0.84 to 0.91 across cells)".
pub fn bleed_line(b: &Bleed) -> String {
    let names = if b.markers.len() == 2 {
        format!("{} and {}", b.markers[0], b.markers[1])
    } else {
        "Two channels".into()
    };
    let values: Vec<f64> = b.by_sample.values().copied().collect();
    let range = match (
        values.iter().copied().reduce(f64::min),
        values.iter().copied().reduce(f64::max),
    ) {
        (Some(lo), Some(hi)) if (hi - lo).abs() >= 0.005 => {
            format!(" ({:.2} to {:.2} across cells)", lo, hi)
        }
        _ => format!(" ({:.2} across cells)", b.correlation),
    };
    let reach = if b.markers.len() == 2 {
        format!(
            ": {}’s light may reach the {} channel.",
            b.markers[0], b.markers[1]
        )
    } else {
        ".".into()
    };
    format!("{names} rise and fall together in every sample{range}{reach}")
}

pub fn check_body(page: &Page, a: &Actions) -> View {
    if super::skipped_step(page, GuidedStepId::CheckCells) {
        return super::skipped_body(page, GuidedStepId::CheckCells);
    }
    let p = gp();
    let c = &page.g.cells;
    let find = facts::find(page.analysis);
    let check = facts::check(page.analysis);
    let mut body = column()
        .gap(px(look::GAP_8))
        .test_id("check-cells")
        .child(title(if c.dab_bands.is_some(){"Mark nuclei"}else{"Check the cells"}))
        .child(prose(if c.dab_bands.is_some(){"Open each field. Select 0–3 and click a centre or an existing outline. Choose Draw to trace a nucleus, then grade it. Check all eligible tissue, including pale nuclei. Confirm the same original, scale and alignment across the field before accepting QuPath marks."}else{CHECK_PROSE}));
    if let Some(error) = &page.g.error {
        body = body.child(line(error.clone(), p.err).max_w(px(WIDE)));
    }
    let Some(run) = find.full.as_ref() else {
        return body.child(muted(
            "Find the cells first: this step looks at their outlines.",
        ));
    };
    if c.hand.is_some() {
        return body.child(hand_count(page, a, &check));
    }
    let (cells, fields, median) = found_counts(page, run);
    if c.dab_bands.is_some() {
        let pick = a.cells.act(|wb| wb.images_qupath_pick());
        body = body.child(row().child(small_button(
            "Bring nuclear outlines from QuPath…",
            Kind::Plain,
            !page.sending(),
            move || pick(),
        )));
        if let Some(card) = super::qupath::import_card(page, a) {
            body = body.child(card);
        }
        for (index, field) in run.fields.iter().enumerate() {
            let open = a.open_field.clone();
            let id = field.field.clone();
            body = body.child(check_row(
                if field.ungraded > 0 {
                    Mark::Warn
                } else {
                    Mark::Ok
                },
                &format!("Field {}", index + 1),
                view().child(t(format!(
                    "{} marks · {} ungraded",
                    field.cells, field.ungraded
                ))),
                vec![small_button(
                    "Open field",
                    Kind::Plain,
                    !page.sending(),
                    move || open(id.clone()),
                )],
                index == 0,
                &format!("dab-field-{index}"),
            ));
        }
        return body.child(fix_list(page, a, &check));
    }
    let auto = &check.autofluorescence;
    let excluded_bright = if auto.exclude { auto.excluded_cells } else { 0 };
    body = body.child(
        row()
            .gap(px(look::GAP_8))
            .child(tile(count(cells), "cells", None))
            .child(tile(
                count(excluded_bright),
                "left out, bright in every channel",
                None,
            ))
            .child(tile(check.fixes().to_string(), "fixes", None))
            .child(tile(
                check.regions().to_string(),
                if check.regions() == 1 {
                    "region excluded"
                } else {
                    "regions excluded"
                },
                None,
            )),
    );
    body = body.child(rows(page, a, &check, run, (cells, fields, median)));
    match c.check_detail {
        Some(CheckDetail::Bleed) if !check.bleed_through.is_empty() => {
            body = body.child(bleed_detail(&check));
        }
        Some(CheckDetail::Fixes) => body = body.child(fix_list(page, a, &check)),
        _ => {}
    }
    if let Some(done) = &c.hand_done {
        let marked: usize = done.iter().map(Vec::len).sum();
        body = body.child(super::mark_line(
            Mark::Ok,
            format!(
                "Counted by hand: {} in {}. Continue compares them with Sandhill’s outlines; the report gets both shares.",
                words::n(marked, "nucleus", "nuclei"),
                words::n(done.len(), "patch", "patches")
            ),
            false,
        ));
    }
    body.child(check_sheet(page, a, &check))
}

/// The checks, each with what it found and what can be done.
fn rows(
    page: &Page,
    a: &Actions,
    check: &CheckFacts,
    run: &CellRun,
    (cells, fields, median): (u64, usize, u64),
) -> View {
    let p = gp();
    let busy = page.sending() || page.g.running.is_some();
    let c = &page.g.cells;
    let mut b = view()
        .max_w(px(WIDE + 160.0))
        .rounded(px(look::RADIUS))
        .border(px(look::HAIRLINE))
        .border_color(p.line)
        .overflow_hidden()
        .test_id("check-rows");
    let first_field = run
        .fields
        .iter()
        .find(|f| f.cells > 0)
        .map(|f| f.field.clone())
        .unwrap_or_default();
    let open = a.open_field.clone();
    b = b.child(check_row(
        Mark::Ok,
        "Cells found",
        view().child(t(format!(
            "{} in {}; a median of {} a field.",
            count(cells),
            words::n(fields, "field", "fields"),
            count(median)
        ))),
        vec![
            small_button("Open the Image View", Kind::Plain, true, move || {
                open(first_field.clone())
            })
            .test_id("check-open-view"),
        ],
        true,
        "check-found",
    ));
    for (field, n, sample_median) in low_fields(page, run) {
        let (show, ask) = (a.open_field.clone(), a.leave_out_ask.clone());
        let (f1, f2) = (field.clone(), field.clone());
        b = b.child(check_row(
            Mark::Warn,
            "Few cells in a field",
            view().child(t(format!(
                "{} has {} cells, under a tenth of its sample’s median ({}).",
                words::field_place(page.imaging, &field),
                count(n),
                count(sample_median)
            ))),
            vec![
                small_button("Show", Kind::Plain, true, move || show(f1.clone()))
                    .test_id("check-few-show"),
                small_button("Leave Out a Field…", Kind::Plain, !busy, move || {
                    ask(f2.clone())
                })
                .test_id("check-few-leave-out"),
            ],
            false,
            "check-few",
        ));
        if let Some((asked, reason)) = &page.g.leave_out
            && *asked == field
        {
            b = b.child(super::quality::leave_out_row(page, a, asked, *reason));
        }
    }
    // The autofluorescence switch, Image quality's (question 511).
    let auto = &check.autofluorescence;
    let exclude = page
        .g
        .exclude_autofluorescence
        .unwrap_or(page.imaging.settings.exclude_autofluorescence);
    let confirmed = page
        .g
        .settings_confirmed
        .unwrap_or(page.imaging.settings.settings_confirmed);
    let set = a.quality.clone();
    let (kind, text_) = if auto.candidates == 0 && auto.excluded_cells == 0 {
        (
            Mark::Ok,
            "No objects shine in every channel at once.".to_string(),
        )
    } else if exclude {
        (
            Mark::Ok,
            format!(
                "{} shine in every channel at once: left out, as set in Image quality. Their outlines stay, dashed, in the image view.",
                words::n(
                    auto.excluded_cells.max(auto.candidates) as usize,
                    "object",
                    "objects"
                )
            ),
        )
    } else {
        (
            Mark::Note,
            format!(
                "{} shine in every channel at once and are counted. The switch leaves them out; Positive cells and the steps after it then go out of date.",
                words::n(auto.candidates as usize, "object", "objects")
            ),
        )
    };
    b = b.child(check_row(
        kind,
        "Bright in every channel",
        view().child(t(text_)),
        vec![toggle(
            exclude,
            words::LEAVE_OUT_BRIGHT,
            "check-autofluorescence-switch",
            move |on| set(confirmed, on),
        )],
        false,
        "check-autofluorescence",
    ));
    // Bleed-through without single-stained controls (question 510).
    if check.bleed_through.is_empty() {
        b = b.child(check_row(
            Mark::Ok,
            "Bleed-through",
            view().child(t(if check.used_single_stained {
                "The single-stained controls show no channel reaching another."
            } else {
                "No pair of channels rises and falls together in every sample."
            })),
            Vec::new(),
            false,
            "check-bleed",
        ));
    } else {
        let set = a.cells.with(|wb, d| wb.images_check_detail(d));
        let open = c.check_detail == Some(CheckDetail::Bleed);
        let mut found = view().gap(px(look::GAP_2));
        for pair in &check.bleed_through {
            found = found.child(t(bleed_line(pair)));
        }
        b = b.child(check_row(
            Mark::Warn,
            "Bleed-through",
            found,
            vec![
                small_button(
                    if open {
                        "Hide"
                    } else if check.bleed_through.len() == 1 {
                        "Show the Pair"
                    } else {
                        "Show the Pairs"
                    },
                    Kind::Plain,
                    true,
                    move || set(if open { None } else { Some(CheckDetail::Bleed) }),
                )
                .test_id("check-show-bleed"),
            ],
            false,
            "check-bleed",
        ));
    }
    // Count a Few by Hand (question 509).
    let hand = a.cells.act(|wb| wb.images_hand_count(true));
    let (kind, text_, label) = match (&check.hand_score, &c.hand_done) {
        (Some(s), None) => (
            Mark::Ok,
            format!(
                "Sandhill found {} of your {} nuclei; {} of its nuclei were real.",
                share(s.recall),
                count(s.hand_marked),
                share(s.precision)
            ),
            "Count Again…",
        ),
        (_, Some(_)) => (
            Mark::Ok,
            "Counted; compared with Sandhill’s outlines when you continue.".to_string(),
            "Count Again…",
        ),
        _ => (
            Mark::Note,
            "Optional: click every nucleus in 3 patches to measure how well the outlines match yours. The report gets both shares.".to_string(),
            "Count a Few by Hand…",
        ),
    };
    b = b.child(check_row(
        kind,
        "Count a Few by Hand",
        view().child(t(text_)),
        vec![
            small_button(
                label,
                Kind::Plain,
                !busy && !check.manual_patches.is_empty(),
                move || hand(),
            )
            .test_id("check-hand"),
        ],
        false,
        "check-hand-row",
    ));
    // The fixes made in the image view (question 507).
    let fixes = fixes_line(check);
    let regions = check.regions();
    let region_text = (regions > 0).then(|| {
        let places: Vec<String> = check
            .excluded_regions
            .iter()
            .filter(|(_, r)| !r.is_empty())
            .map(|(f, _)| words::field_place(page.imaging, f))
            .collect();
        format!(
            "{} excluded in {}",
            words::n(regions, "region", "regions"),
            places.join(", ")
        )
    });
    let summary = match (fixes, region_text) {
        (Some(f), Some(r)) => format!("{f}; {r}."),
        (Some(f), None) => format!("{f}."),
        (None, Some(r)) => format!("{r}."),
        (None, None) => {
            let open = "Open a field in the image view to remove, merge, split or draw cells, or exclude a region.";
            match check.undone_fixes.len() {
                0 => format!("None yet. {open}"),
                n => format!("None now; {} undone. {open}", words::n(n, "fix", "fixes")),
            }
        }
    };
    let mut buttons = Vec::new();
    // The list also keeps the fixes undone.
    if check.fixes() > 0 || regions > 0 || !check.undone_fixes.is_empty() {
        let set = a.cells.with(|wb, d| wb.images_check_detail(d));
        let open = c.check_detail == Some(CheckDetail::Fixes);
        buttons.push(
            small_button(
                if open {
                    "Hide the List"
                } else {
                    "Show the List"
                },
                Kind::Plain,
                true,
                move || set(if open { None } else { Some(CheckDetail::Fixes) }),
            )
            .test_id("check-show-fixes"),
        );
    }
    if check.fixes() > 0 {
        let undo = a.cells.act(|wb| wb.images_undo_fix());
        buttons
            .push(small_button("Undo", Kind::Plain, !busy, move || undo()).test_id("check-undo"));
    }
    b.child(check_row(
        if check.fixes() > 0 || regions > 0 {
            Mark::Ok
        } else {
            Mark::Note
        },
        "Fixes",
        view().child(t(summary)),
        buttons,
        false,
        "check-fixes",
    ))
}

fn share(v: Option<f64>) -> String {
    v.map(|v| format!("{:.0}%", v * 100.0))
        .unwrap_or_else(|| "—".into())
}

/// The bleed-through pairs, sample by sample.
fn bleed_detail(check: &CheckFacts) -> View {
    let mut v = column().gap(px(look::GAP_8)).test_id("check-bleed-detail");
    for pair in &check.bleed_through {
        let name = if pair.markers.len() == 2 {
            format!("{} and {}", pair.markers[0], pair.markers[1])
        } else {
            "The pair".into()
        };
        let mut table = Fitted::new(vec![col("Sample", 150.0), col(&name, 140.0).number()]);
        for (i, (sample, value)) in pair.by_sample.iter().enumerate() {
            table.row(
                table_row(false, i % 2 == 1),
                vec![said(sample.clone()), said(format!("{value:.2}"))],
            );
        }
        let second = pair.markers.get(1).cloned().unwrap_or_default();
        v = v
            .child(super::mark_line(Mark::Warn, bleed_line(pair), true))
            .child(table.draw(table_box().test_id("check-bleed-table"), 0.0))
            .child(muted(
                "Each cell’s brightness in two channels, after background. Markers that sit in different places shouldn’t rise together in every cell of every sample. Single-stained controls would settle it; correcting from them comes in the next version.",
            ))
            .child(muted(format!(
                "Carried on: Positive cells and Compare groups show this warning beside {second}, and the report says it beside every {second} result."
            )));
        if !pair.note.is_empty() {
            v = v.child(muted(pair.note.clone()));
        }
    }
    v
}

/// What a fix did, in words: "cell 1,204 removed".
pub fn fix_words(fix: &serde_json::Value) -> String {
    match fix["kind"].as_str() {
        Some("grade") => format!(
            "Nucleus {} · grade {}",
            fix["result_cells"][0], fix["grade"]
        ),
        Some("remove") => format!("cell {} removed", count(fix["cell"].as_u64().unwrap_or(0))),
        Some("merge") => {
            let cells: Vec<String> = fix["cells"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|c| c.as_u64())
                .map(count)
                .collect();
            format!("cells {} merged", cells.join(" and "))
        }
        Some("split") => format!(
            "cell {} split in two",
            count(fix["cell"].as_u64().unwrap_or(0))
        ),
        Some("draw") => "a missed cell drawn".to_string(),
        _ => "a fix".to_string(),
    }
}

/// The cell IDs a fix used (`cell`, `cells`) and those it left
/// (`result_cells`).
fn fix_cells(fix: &serde_json::Value) -> (Vec<u64>, Vec<u64>) {
    let list = |v: &serde_json::Value| -> Vec<u64> {
        v.as_array()
            .into_iter()
            .flatten()
            .filter_map(serde_json::Value::as_u64)
            .collect()
    };
    let mut used = list(&fix["cells"]);
    used.extend(fix["cell"].as_u64());
    (used, list(&fix["result_cells"]))
}

/// How many later fixes in the same field go with fix `index`: those
/// that use its cells, or the cells of one that goes, as the daemon
/// undoes them.
pub fn dependents(fixes: &[serde_json::Value], index: usize) -> usize {
    let Some(first) = fixes.get(index) else {
        return 0;
    };
    let (used, left) = fix_cells(first);
    let mut affected: std::collections::BTreeSet<u64> = used.into_iter().chain(left).collect();
    let mut n = 0;
    for fix in fixes.iter().skip(index + 1) {
        let (used, left) = fix_cells(fix);
        if used.iter().any(|c| affected.contains(c)) {
            n += 1;
            affected.extend(used);
            affected.extend(left);
        }
    }
    n
}

/// A listed fix: its field, and its place among that field's fixes.
type FixAt = (String, usize);

/// Every fix, newest first: the field, what was done, when, and Undo…
/// asked in its row; then the fixes undone.
fn fix_list(page: &Page, a: &Actions, check: &CheckFacts) -> View {
    let p = gp();
    let busy = page.sending() || page.g.running.is_some();
    let when_of = |at: i64| {
        use chrono::TimeZone;
        chrono::Local
            .timestamp_millis_opt(at)
            .single()
            .map(|t| t.format("%-d %b, %H:%M").to_string())
            .unwrap_or_default()
    };
    // (time, words, the fix's field and place among its field's fixes)
    let mut rows: Vec<(i64, String, Option<FixAt>)> = Vec::new();
    for (field, fixes) in &check.corrections {
        let place = words::field_place(page.imaging, field);
        for (i, fix) in fixes.iter().enumerate() {
            rows.push((
                fix["at_ms"].as_i64().unwrap_or(0),
                format!("{place} · {}", fix_words(fix)),
                Some((field.clone(), i)),
            ));
        }
    }
    for (field, regions) in &check.excluded_regions {
        let place = words::field_place(page.imaging, field);
        for r in regions {
            rows.push((r.at_ms, format!("{place} · a region excluded"), None));
        }
    }
    rows.sort_by_key(|r| std::cmp::Reverse(r.0));
    let asked = page.g.cells.undo_asked.clone();
    // As wide as the checks above it.
    let mut v = column()
        .gap(px(look::GAP_2))
        .max_w(px(WIDE + 160.0))
        .test_id("check-fix-list");
    for (at, what, fix) in rows {
        if let Some((field, index)) = fix.as_ref()
            && asked.as_ref() == Some(&(field.clone(), *index))
        {
            let later = check
                .corrections
                .get(field)
                .map_or(0, |f| dependents(f, *index));
            let note = if later > 0 {
                format!(
                    "Also undoes the {} in this field that {} its cells; the field is measured again.",
                    words::n(later, "later fix", "later fixes"),
                    if later == 1 { "uses" } else { "use" }
                )
            } else {
                "The field is measured again; no later fix uses its cells.".to_string()
            };
            let cancel = a
                .cells
                .act(|wb| wb.guide.images.update(|g| g.cells.undo_asked = None));
            let (field_, index_) = (field.clone(), *index);
            let go = a
                .cells
                .act(move |wb| wb.images_undo_listed_fix(field_.clone(), index_));
            look::on_escape({
                let cancel = cancel.clone();
                move || cancel()
            });
            v = v.child(
                row()
                    .gap(px(look::GAP_8))
                    .px(px(look::GAP_6))
                    .bg(p.ink(look::ROW_HOVER))
                    .rounded(px(look::CONTROL_RADIUS))
                    .test_id("check-undo-ask")
                    .child(t(format!("Undo {what}?")).font_weight(FontWeight::SEMIBOLD))
                    .child(line(note, p.muted))
                    .child(
                        small_button("Cancel", Kind::Plain, true, move || cancel())
                            .test_id("check-undo-cancel"),
                    )
                    .child(red_button("Undo", !busy, move || go()).test_id("check-undo-confirm")),
            );
            continue;
        }
        let mut r = row()
            .gap(px(look::GAP_8))
            .child(t(what))
            .child(line(when_of(at), p.muted));
        if let Some((field, index)) = fix {
            let ask = a.cells.act(move |wb| {
                let asked = Some((field.clone(), index));
                wb.guide.images.update(|g| g.cells.undo_asked = asked);
            });
            r = r.child(
                small_button("Undo…", Kind::Plain, !busy, move || ask())
                    .test_id(&format!("check-undo-fix-{index}")),
            );
        }
        v = v.child(r);
    }
    v = v.child(muted(
        "Every fix is kept in the record with the field, the cell and the time, and listed in the report. Undo takes back the last one; Undo… in a row takes back that one.",
    ));
    // The fixes undone, newest first.
    let mut undone: Vec<&serde_json::Value> = check.undone_fixes.iter().collect();
    undone.sort_by_key(|u| std::cmp::Reverse(u["at_ms"].as_i64().unwrap_or(0)));
    if !undone.is_empty() {
        v = v.child(
            t("Undone")
                .font_weight(FontWeight::MEDIUM)
                .mt(px(look::GAP_6)),
        );
        for u in undone {
            let place = words::field_place(page.imaging, u["field"].as_str().unwrap_or_default());
            let why = if u["reason"].as_str() == Some("depends_on_undone_fix") {
                ", with the fix whose cells it used"
            } else {
                ""
            };
            v = v.child(
                row()
                    .gap(px(look::GAP_8))
                    .child(
                        t(format!("{place} · {}{why}", fix_words(&u["fix"]))).text_color(p.muted),
                    )
                    .child(line(
                        format!("undone {}", when_of(u["at_ms"].as_i64().unwrap_or(0))),
                        p.muted,
                    )),
            );
        }
    }
    v
}

/// The check sheet: patches 100 µm across from every sample, with their
/// outlines; a click opens the field.
fn check_sheet(page: &Page, a: &Actions, check: &CheckFacts) -> View {
    let p = gp();
    if check.patches.is_empty() {
        return view();
    }
    let mut by_sample: Vec<(String, Vec<&CellPatch>)> = Vec::new();
    for patch in &check.patches {
        let sample = page
            .imaging
            .fields
            .iter()
            .find(|f| f.id == patch.field)
            .map(|f| f.sample.clone())
            .unwrap_or_default();
        match by_sample.iter_mut().find(|(s, _)| *s == sample) {
            Some((_, list)) => list.push(patch),
            None => by_sample.push((sample, vec![patch])),
        }
    }
    let blind = &check.blind_samples;
    let busy = page.sending() || page.g.running.is_some();
    let refresh = a.cells.act(|wb| wb.images_new_patches());
    let mut grid = view()
        .flex_row()
        .flex_wrap()
        .gap(px(look::GAP_12))
        .max_w(px(WIDE + 160.0));
    for (sample, patches) in by_sample {
        let name = blind.get(&sample).cloned().unwrap_or(sample);
        let mut strip = view().flex_row().gap(px(3.0));
        for patch in patches {
            let mut spec = OutlineSpec::new(
                page.g.project.clone().unwrap_or_default(),
                patch.field.clone(),
                page.imaging.revision,
            );
            spec.selected = Vec::new();
            let open = a.open_field.clone();
            let id = patch.field.clone();
            strip = strip.child(
                view()
                    .on_press(move || open(id.clone()))
                    .child(a.cells.patch(
                        patch.field.clone(),
                        72.0,
                        [patch.x, patch.y, patch.width, patch.height],
                        spec,
                    )),
            );
        }
        grid = grid.child(
            column()
                .gap(px(look::GAP_2))
                .child(line(name, p.muted))
                .child(strip),
        );
    }
    column()
        .gap(px(look::GAP_6))
        .test_id("check-sheet")
        .child(
            row()
                .child(bold("Check sheet"))
                .child(line(
                    if page.g.cells.dab_bands.is_some() { "Random patches from each donor. Open the field to check and correct the outlines.".into() } else {format!(
                        "Patches 100 µm across from each sample, chosen at random; each bar is {}. A click opens the field.",
                        crate::images::paint::scale_words(100.0).unwrap_or_else(|| "20 µm".into())
                    )},
                    p.muted,
                ))
                .child(
                    small_button("New Patches", Kind::Plain, !busy, move || refresh())
                        .test_id("check-new-patches"),
                ),
        )
        .child(grid)
}

/// Count a Few by Hand: a patch, every nucleus clicked, Sandhill's
/// outlines hidden until the end (question 509).
fn hand_count(page: &Page, a: &Actions, check: &CheckFacts) -> View {
    let p = gp();
    let Some(hand) = page.g.cells.hand.as_ref() else {
        return view();
    };
    let Some(patch) = check.manual_patches.get(hand.patch) else {
        return view();
    };
    const W: f32 = 320.0;
    let scale = f64::from(W) / f64::from(patch.width.max(1));
    let marks = hand.marks.get(hand.patch).cloned().unwrap_or_default();
    let mut dots = view().absolute().top(px(0.0)).left(px(0.0)).size_full();
    for m in &marks {
        let x = (m[0] - f64::from(patch.x)) * scale;
        let y = (m[1] - f64::from(patch.y)) * scale;
        dots = dots.child(
            view()
                .absolute()
                .left(px(x as f32 - 4.5))
                .top(px(y as f32 - 4.5))
                .size(px(9.0))
                .rounded_full()
                .bg(look::both(0xff3b30, 0xff3b30))
                .border_1()
                .border_color(look::both(0xffffff, 0xffffff)),
        );
    }
    // The pointer's place, read when the click lands.
    let at = Rc::new(Cell::new((0.0_f64, 0.0_f64)));
    let at2 = at.clone();
    let mark_at = a
        .cells
        .with(|wb, (x, y): (f64, f64)| wb.images_hand_mark(x, y, 6.0));
    let (px0, py0) = (f64::from(patch.x), f64::from(patch.y));
    let picture = view()
        .relative()
        .w(px(W))
        .h(px(W))
        .flex_none()
        .cursor(Cursor::Crosshair)
        .test_id("check-hand-patch")
        .on_mouse_move(move |e: &MouseEvent| {
            at2.set((f64::from(e.position.x.0), f64::from(e.position.y.0)));
        })
        .on_press(move || {
            let (x, y) = at.get();
            mark_at((px0 + x / scale, py0 + y / scale));
        })
        .child(a.cells.outlined(
            patch.field.clone(),
            W,
            Some([patch.x, patch.y, patch.width, patch.height]),
            None,
        ))
        .child(dots);
    let earlier: Vec<String> = hand
        .marks
        .iter()
        .enumerate()
        .take(hand.patch)
        .map(|(i, m)| format!("Patch {}: {} marked.", i + 1, m.len()))
        .collect();
    let last = hand.patch + 1 >= hand.marks.len();
    let (undo, next, stop) = (
        a.cells.act(|wb| wb.images_hand_undo()),
        a.cells.act(|wb| wb.images_hand_next()),
        a.cells.act(|wb| wb.images_hand_count(false)),
    );
    column()
        .gap(px(look::GAP_8))
        .test_id("check-hand")
        .child(top(
            format!(
                "Count a Few by Hand · patch {} of {}",
                hand.patch + 1,
                hand.marks.len()
            ),
            Some("Click every nucleus you see; click one again to take it back. Sandhill’s outlines are hidden until you finish, so they can’t lead your eye.".into()),
        ))
        .child(
            view()
                .flex_row()
                .items_start()
                .gap(px(look::GAP_12))
                .child(picture)
                .child(
                    column()
                        .gap(px(look::GAP_4))
                        .max_w(px(340.0))
                        .child(t(format!(
                            "{} marked on this patch",
                            words::n(marks.len(), "nucleus", "nuclei")
                        )))
                        .children(
                            (!earlier.is_empty()).then(|| line(earlier.join(" "), p.muted)),
                        )
                        .child(line(
                            if page.g.cells.dab_bands.is_some() {"Random patches. The donor and field are shown when you finish."} else {"Patches 100 µm across, from samples chosen at random. The patch’s sample and field are shown when you finish."},
                            p.muted,
                        ))
                        .child(
                            row()
                                .child(
                                    small_button("Undo", Kind::Plain, !marks.is_empty(), move || {
                                        undo()
                                    })
                                    .test_id("check-hand-undo"),
                                )
                                .child(
                                    small_button(
                                        if last { "Finish" } else { "Next Patch" },
                                        Kind::Primary,
                                        true,
                                        move || next(),
                                    )
                                    .test_id("check-hand-next"),
                                )
                                .child(
                                    small_button("Stop Counting", Kind::Plain, true, move || {
                                        stop()
                                    })
                                    .test_id("check-hand-stop"),
                                ),
                        ),
                ),
        )
}

pub fn check_footer(page: &Page, a: &Actions) -> View {
    if super::skipped_step(page, GuidedStepId::CheckCells) {
        return super::skipped_footer(a);
    }
    if let Some(ask) = find_again_bar(page, a) {
        return ask;
    }
    let busy = page.sending() || page.g.running.is_some();
    let find = facts::find(page.analysis);
    let check = facts::check(page.analysis);
    let Some(run) = find.full.as_ref() else {
        return bar(
            Mark::Warn,
            "Find the cells first.".into(),
            vec![small_button("Continue", Kind::Primary, false, || {}).test_id("guided-continue")],
        );
    };
    if let Some(hand) = &page.g.cells.hand {
        return super::plain_bar(
            format!(
                "Counting by hand: patch {} of {}",
                hand.patch + 1,
                hand.marks.len()
            ),
            vec![small_button("Continue", Kind::Primary, false, || {}).test_id("guided-continue")],
        );
    }
    if page.g.cells.dab_bands.is_some() {
        let remaining: u64 = run.fields.iter().map(|f| u64::from(f.ungraded)).sum();
        if remaining > 0 {
            return bar(
                Mark::Warn,
                format!("{remaining} still ungraded. Grade or exclude each one before confirming."),
                vec![],
            );
        }
        let go = a.cells.act(|wb| wb.images_confirm_cells());
        return bar(
            Mark::Ok,
            "Confirm all fields and imported positions have been checked.".into(),
            vec![
                small_button("Confirm review", Kind::Primary, !busy, move || go())
                    .test_id("guided-continue"),
            ],
        );
    }
    let warnings = low_fields(page, run).len() + check.bleed_through.len();
    let again = a.cells.act(|wb| wb.images_find_again_ask(true));
    let go = a.cells.act(|wb| wb.images_confirm_cells());
    let confirmed = crate::quick::guided::finished(page.status(GuidedStepId::CheckCells));
    let message = if warnings > 0 {
        format!(
            "{}: look at {}, then continue.",
            words::n(warnings, "warning", "warnings"),
            if warnings == 1 { "it" } else { "each" }
        )
    } else if confirmed {
        "Checked: ready for Positive cells".into()
    } else {
        "Look at the outlines, then continue.".into()
    };
    bar(
        if warnings > 0 { Mark::Warn } else { Mark::Ok },
        message,
        vec![
            small_button("Find Again…", Kind::Plain, !busy, move || again())
                .test_id("check-find-again"),
            small_button("Continue", Kind::Primary, !busy, move || go()).test_id("guided-continue"),
        ],
    )
}

/// The rail's line for Check the cells.
pub fn check_rail(page: &Page) -> Option<String> {
    facts::find(page.analysis).full.as_ref()?;
    let check = facts::check(page.analysis);
    let fixes = check.fixes();
    let regions = check.regions();
    Some(match (fixes, regions) {
        (0, 0) => "no fixes".into(),
        (f, 0) => words::n(f, "fix", "fixes"),
        (0, r) => format!("{} excluded", words::n(r, "region", "regions")),
        (f, r) => format!(
            "{} · {} excluded",
            words::n(f, "fix", "fixes"),
            words::n(r, "region", "regions")
        ),
    })
}
