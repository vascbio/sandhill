//! Your samples (drawn as `p-page`): what one sample is, each sample's
//! fields and factors from the confirmed names or a sample sheet, the
//! design checks, and the cards: Pairs, Controls, the sample sheet and
//! Open as Table. Controls are never samples here.

use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_proto::{GuidedStatus, GuidedStepId, ImageSampleUnit};

use super::super::run::samples_of;
use super::super::{SamplesDraft, words};
use super::{
    Act, Actions, Mark, Page, WIDE, bar, card, cell, dropdown_with, mark_line, muted, number_cell,
};
use crate::look;
use crate::quick::guided::copying::{typed, yes_no};
use crate::quick::guided::reads::view::{scrolling_table, table_box, table_row, tick, title};
use crate::quick::guided::view::{bold, column, prose, row, t};
use crate::quick::view::{field, gp, line, pill, small_button};
use crate::welcome::widgets::Kind;

/// The draft differs from what the record has.
pub fn changed(page: &Page) -> bool {
    let Some(d) = page.g.samples.as_ref() else {
        return false;
    };
    let now = samples_of(d);
    let saved = &page.imaging.samples;
    now.unit != saved.unit
        || now.group_factor != saved.group_factor
        || now.batch_factor != saved.batch_factor
        || now.rows.len() != saved.rows.len()
        || now
            .rows
            .iter()
            .zip(&saved.rows)
            .any(|(a, b)| a.sample != b.sample || a.keep != b.keep || a.factors != b.factors)
}

fn factor_names(d: &SamplesDraft) -> Vec<String> {
    d.factors.iter().map(|f| f.get()).collect()
}

pub fn samples_body(page: &Page, a: &Actions) -> View {
    let p = gp();
    let mut body = column()
        .gap(px(look::GAP_8))
        .child(title("Your samples"))
        .child(prose(words::SAMPLES_EXPLAINED));
    if let Some(error) = &page.g.error {
        body = body.child(line(error.clone(), p.err).max_w(px(WIDE)));
    }
    let Some(d) = page.g.samples.as_ref() else {
        return body.child(muted(
            "Confirm Your images first: the samples come from the names it confirms.",
        ));
    };
    body = body.child(unit_row(d, a));
    let names = factor_names(d);
    let rows: Vec<(String, std::collections::BTreeMap<String, String>)> = samples_of(d)
        .rows
        .into_iter()
        .filter(|r| r.keep)
        .map(|r| (r.sample, r.factors))
        .collect();
    body = body.child(bold(words::samples_summary(
        &rows,
        d.group.and_then(|i| names.get(i)).map(String::as_str),
        d.pairs.and_then(|i| names.get(i)).map(String::as_str),
        d.unit,
    )));
    let checks = &page.imaging.samples.checks;
    if checks.is_empty() || changed(page) {
        let usable: Vec<u32> = page
            .imaging
            .samples
            .rows
            .iter()
            .filter(|r| r.keep)
            .map(|r| r.usable_fields)
            .collect();
        if checks.is_empty() {
            let group = d.group.and_then(|i| names.get(i)).map(String::as_str);
            let (ok, short) = words::samples_ok(&rows, group, &usable);
            for line in short {
                body = body.child(mark_line(Mark::Warn, line, true));
            }
            for line in ok {
                body = body.child(mark_line(Mark::Ok, line, false));
            }
        }
    }
    for check in checks {
        body = body.child(mark_line(Mark::Warn, check.clone(), true));
    }
    body.child(
        view()
            .flex_row()
            .flex_wrap()
            .items_start()
            .gap(px(look::GAP_12))
            .child(table(page, a, d))
            .child(cards(page, a, d)),
    )
}

fn unit_row(d: &SamplesDraft, a: &Actions) -> View {
    let mut pills = view()
        .flex_row()
        .gap(px(look::GAP_2))
        .p(px(look::GAP_2))
        .rounded_full()
        .bg(gp().ink(look::ROW_HOVER));
    for (ix, unit) in words::UNITS.iter().enumerate() {
        let set = a.unit.clone();
        let unit = *unit;
        pills = pills.child(
            pill(words::unit_label(unit), d.unit == Some(unit), move || {
                set(unit)
            })
            .test_id(&format!("samples-unit-{ix}")),
        );
    }
    row()
        .child(t("What one sample is:"))
        .child(pills)
        .child(muted(words::UNIT_NOTE))
}

const KEEP: f32 = 64.0;
const SAMPLE: f32 = 120.0;
const FIELDS: f32 = 54.0;
const FACTOR: f32 = 112.0;
const ADD: f32 = 96.0;

fn table(page: &Page, a: &Actions, d: &SamplesDraft) -> View {
    let p = gp();
    let head = |s: &str| t(s.to_string()).font_weight(FontWeight::SEMIBOLD);
    let all = d.rows.iter().all(|(_, keep, _)| *keep);
    let mut header = table_row(true, false)
        .child(cell(
            Some(KEEP),
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_4))
                .child(tick(Some(all), false, "Keep every sample", |_| {}))
                .child(head("Keep")),
        ))
        .child(cell(Some(SAMPLE), head("Sample")))
        .child(number_cell(FIELDS, "Fields"));
    for (ix, name) in d.factors.iter().enumerate() {
        let (group, pairs) = (a.group.clone(), a.pairs.clone());
        let is_group = d.group == Some(ix);
        let is_pairs = d.pairs == Some(ix);
        let menu: Vec<(String, bool, Act)> = vec![
            (
                "Compare These Groups".into(),
                is_group,
                Rc::new(move || group(if is_group { None } else { Some(ix) })) as Act,
            ),
            (
                "Use as Pairs".into(),
                is_pairs,
                Rc::new(move || pairs(if is_pairs { None } else { Some(ix) })) as Act,
            ),
        ];
        let role = if is_group {
            "groups"
        } else if is_pairs {
            "pairs"
        } else {
            "factor"
        };
        header = header.child(cell(
            Some(FACTOR),
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_2))
                .child(
                    field(*name, "Factor")
                        .w(px(FACTOR - 34.0))
                        .test_id(&format!("samples-factor-{ix}")),
                )
                .child(typed(*name))
                .child(
                    view()
                        .role(AccessibilityRole::Button)
                        .label(format!("How this factor is used: {role}"))
                        .test_id(&format!("samples-factor-menu-{ix}"))
                        .on_press(move || {
                            use nsh_core::element::desktop::{MenuItem, popup_menu};
                            let items = menu
                                .iter()
                                .map(|(label, on, act)| {
                                    let act = act.clone();
                                    MenuItem::new(label.clone())
                                        .checked(*on)
                                        .on_select(move || act())
                                })
                                .collect();
                            drop(popup_menu(items));
                        })
                        .child(crate::icons::icon("chevron.down", look::icon_tick, p.muted)),
                ),
        ));
    }
    let add = a.add_factor.clone();
    header = header.child(cell(
        Some(ADD),
        small_button("+ Factor", Kind::Plain, true, move || add())
            .select_none()
            .test_id("samples-add-factor"),
    ));
    let mut b = table_box().child(header);
    for (ix, (sample, keep, values)) in d.rows.iter().enumerate() {
        let fields = page
            .imaging
            .samples
            .rows
            .iter()
            .find(|r| r.sample == *sample)
            .map_or(0, |r| r.usable_fields);
        let set = a.keep.clone();
        let mut r = table_row(false, ix % 2 == 1)
            .child(
                cell(
                    Some(KEEP),
                    tick(Some(*keep), true, "Keep this sample", move |on| set(ix, on)),
                )
                .child(yes_no(*keep)),
            )
            .child(cell(Some(SAMPLE), t(sample.clone())))
            .child(number_cell(FIELDS, fields.to_string()));
        for (j, value) in values.iter().enumerate() {
            r = r.child(cell(Some(FACTOR), value_cell(d, a, ix, j, *value)));
        }
        r = r.child(cell(Some(ADD), view()));
        b = b.child(if *keep { r } else { r.opacity(0.55) });
    }
    scrolling_table(
        b,
        KEEP + SAMPLE + FIELDS + FACTOR * d.factors.len() as f32 + ADD,
    )
}

/// A factor's value in a sample's row (drawn as dropdowns in `p-page`):
/// the column's values to pick from, New Value… to type one (the cell
/// becomes a field until Return or leaving it), and Empty.
fn value_cell(
    d: &SamplesDraft,
    a: &Actions,
    row: usize,
    col: usize,
    value: Signal<String>,
) -> View {
    let id = format!("samples-value-{row}-{col}");
    if d.typing == Some((row, col)) {
        let (done, blur, escape) = (
            a.factor_typing.clone(),
            a.factor_typing.clone(),
            a.factor_typing.clone(),
        );
        return view()
            .child(
                field(value, "New value")
                    .w(px(FACTOR - 10.0))
                    .auto_focus(true)
                    .on_submit(move |_: &str| done(None))
                    .on_blur(move || blur(None))
                    .on_key_press(move |key: &str| {
                        if key == "Escape" {
                            escape(None);
                        }
                    })
                    .test_id(&id),
            )
            .child(typed(value));
    }
    // Read untracked, so the page isn't drawn again while a value is typed
    // (the field keeps the keyboard); the typing's end draws it again.
    let now = value.get_untracked();
    let mut values: Vec<String> = Vec::new();
    for (_, _, row_values) in &d.rows {
        if let Some(v) = row_values.get(col) {
            let v = v.get_untracked().trim().to_string();
            if !v.is_empty() && !values.contains(&v) {
                values.push(v);
            }
        }
    }
    let mut items: Vec<Option<(String, bool, Act)>> = values
        .into_iter()
        .map(|v| {
            let set = a.factor_value.clone();
            let on = v == now.trim();
            let pick = v.clone();
            Some((v, on, Rc::new(move || set(row, col, pick.clone())) as Act))
        })
        .collect();
    if !items.is_empty() {
        items.push(None);
    }
    let typing = a.factor_typing.clone();
    items.push(Some((
        "New Value…".into(),
        false,
        Rc::new(move || typing(Some((row, col)))) as Act,
    )));
    let empty = a.factor_value.clone();
    items.push(Some((
        "Empty".into(),
        now.trim().is_empty(),
        Rc::new(move || empty(row, col, String::new())) as Act,
    )));
    dropdown_with(&now, FACTOR - 10.0, &id, items)
}

fn cards(page: &Page, a: &Actions, d: &SamplesDraft) -> View {
    let names = factor_names(d);
    let mut cards = column().gap(px(look::GAP_8)).flex_none();
    let group = d.group.and_then(|i| names.get(i)).cloned();
    // Pairs: a factor other than the groups whose values repeat across them.
    match (d.pairs.and_then(|i| names.get(i)), &group) {
        (Some(pairs), Some(group)) => {
            let off = a.pairs.clone();
            cards = cards.child(
                card("Pairs", 246.0)
                    .child(muted(words::pairs_line(pairs, group, d.unit)))
                    .child(
                        small_button("Not Pairs", Kind::Plain, true, move || off(None))
                            .test_id("samples-not-pairs"),
                    ),
            );
        }
        (None, Some(group)) => {
            if let Some((ix, name)) = names
                .iter()
                .enumerate()
                .find(|(ix, name)| Some(*ix) != d.group && pairs_across(d, *ix) && !name.is_empty())
            {
                let on = a.pairs.clone();
                cards = cards.child(
                    card("Pairs", 246.0)
                        .child(muted(format!(
                            "{name} names the same {} in more than one {group}: use it as pairs for a paired test.",
                            match d.unit {
                                Some(ImageSampleUnit::Person) => "person",
                                Some(ImageSampleUnit::Animal) => "animal",
                                _ => "experiment",
                            }
                        )))
                        .child(
                            small_button("Use as Pairs", Kind::Plain, true, move || on(Some(ix)))
                                .test_id("samples-use-pairs"),
                        ),
                );
            }
        }
        _ => {}
    }
    if let Some(controls) = words::controls_line(page.imaging) {
        cards = cards.child(card("Controls", 246.0).child(muted(controls)));
    }
    let sheet = a.choose_sheet.clone();
    let sheet_line = match &d.from_sheet {
        Some(name) => format!("{name}: the factors come from it, matched by the Sample column."),
        None => {
            let example = d
                .rows
                .first()
                .map(|(sample, _, values)| {
                    let parts: Vec<String> = names
                        .iter()
                        .zip(values)
                        .filter(|(n, v)| !n.is_empty() && !v.get_untracked().is_empty())
                        .map(|(n, v)| format!("{n} {}", v.get_untracked()))
                        .collect();
                    format!(" ({sample}: {})", parts.join(", "))
                })
                .unwrap_or_default();
            format!("None. The factors come from the names Your images confirmed{example}.")
        }
    };
    cards = cards.child(
        card("Sample sheet", 246.0).child(muted(sheet_line)).child(
            small_button("Choose a Sample Sheet…", Kind::Plain, true, move || {
                sheet()
            })
            .test_id("samples-sheet"),
        ),
    );
    let table = a.open_table.clone();
    let saved = page.imaging.samples.table.is_some();
    cards.child(
        card("View assignments", 246.0)
            .child(muted(if saved {
                "Open samples.tsv in the Data Explorer."
            } else {
                "Continue saves samples.tsv; then open it in the Data Explorer."
            }))
            .child(
                small_button("Open as Table", Kind::Plain, saved, move || table())
                    .test_id("samples-open-table"),
            ),
    )
}

/// A factor whose values each appear with more than one group.
fn pairs_across(d: &SamplesDraft, ix: usize) -> bool {
    let Some(group) = d.group else {
        return false;
    };
    let mut seen: std::collections::BTreeMap<String, std::collections::BTreeSet<String>> =
        std::collections::BTreeMap::new();
    for (_, keep, values) in &d.rows {
        if !keep {
            continue;
        }
        let (Some(v), Some(g)) = (values.get(ix), values.get(group)) else {
            continue;
        };
        let (v, g) = (v.get_untracked(), g.get_untracked());
        if !v.is_empty() && !g.is_empty() {
            seen.entry(v).or_default().insert(g);
        }
    }
    !seen.is_empty() && seen.values().all(|groups| groups.len() > 1)
}

pub fn samples_footer(page: &Page, a: &Actions) -> View {
    let busy = page.sending() || page.g.running.is_some();
    let ready_before = matches!(
        page.status(GuidedStepId::Channels),
        GuidedStatus::Done | GuidedStatus::Warning
    );
    let unit = page.g.samples.as_ref().and_then(|d| d.unit);
    let (kind, message) = if !ready_before {
        (Mark::Warn, "Confirm Channels first.".to_string())
    } else if unit.is_none() {
        (
            Mark::Warn,
            "Say what one sample is to continue.".to_string(),
        )
    } else if let Some(first) = page
        .imaging
        .samples
        .checks
        .first()
        .filter(|_| !changed(page))
    {
        (Mark::Warn, first.clone())
    } else {
        (Mark::Ok, "Ready to continue".to_string())
    };
    let done = matches!(
        page.status(GuidedStepId::Samples),
        GuidedStatus::Done | GuidedStatus::Warning
    );
    let changed = changed(page);
    let (save, open) = (a.save_samples.clone(), a.open.clone());
    bar(
        kind,
        message,
        vec![
            small_button(
                "Continue",
                Kind::Primary,
                ready_before && unit.is_some() && !busy,
                move || {
                    if done && !changed {
                        open(GuidedStepId::ImageQuality);
                    } else {
                        save();
                    }
                },
            )
            .test_id("guided-continue"),
        ],
    )
}
