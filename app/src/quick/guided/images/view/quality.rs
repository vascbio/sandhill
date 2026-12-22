//! Image quality (drawn as `q-page`, `q-settings`, `q-focus`, `q-auto`,
//! `q-tiffs`): every check of phase 1 run on every field before anything
//! is measured, each row passed, a warning, a note or later, with what it
//! found and what can be done; Leave Out a Field… asked in its row with a
//! reason; the settings by group, the blurred field beside the sharpest,
//! the autofluorescence examples and their switch (question 494).

use nsh_core::prelude::*;
use sandhill_proto::{GuidedStatus, GuidedStepId, ImageCheck, ImageCheckStatus, ImageQuality};

use super::super::areas::Correction;
use super::super::{Detail, Work, run, words};
use super::corrections;
use super::{
    Actions, Mark, Page, WIDE, bar, cell, mark, mark_line, muted, plain_bar, running_footer, tile,
};
use crate::look;
use crate::quick::guided::reads::view::{scrolling_table, table_box, table_row, tick, title};
use crate::quick::guided::view::{bold, column, prose, row, t};
use crate::quick::view::{field, gp, line, small_button};
use crate::welcome::widgets::Kind;

/// The first three steps are confirmed.
fn ready(page: &Page) -> bool {
    [
        GuidedStepId::Images,
        GuidedStepId::Channels,
        GuidedStepId::Samples,
    ]
    .iter()
    .all(|id| matches!(page.status(*id), GuidedStatus::Done | GuidedStatus::Warning))
}

pub fn quality_body(page: &Page, a: &Actions, history: Option<View>) -> View {
    let p = gp();
    let mut body = column()
        .gap(px(look::GAP_8))
        .child(title("Image quality"))
        .child(prose(words::QUALITY_EXPLAINED));
    if let Some(error) = &page.g.error {
        body = body.child(line(error.clone(), p.err).max_w(px(WIDE)));
    }
    if let Some((Work::Quality, log)) = &page.g.failed {
        body = body.child(mark_line(
            Mark::No,
            "Checking the images stopped before the end.",
            true,
        ));
        if !log.is_empty() {
            body = body.child(muted(log.clone()));
        }
    }
    if let Some((Work::Calibrate, log)) = &page.g.failed {
        body = body.child(mark_line(
            Mark::No,
            "The correction stopped before the end.",
            true,
        ));
        if !log.is_empty() {
            body = body.child(muted(log.clone()));
        }
    }
    if page.g.running(Work::Quality) {
        let progress = page
            .g
            .running
            .as_ref()
            .and_then(|r| run::progress_line(&r.job.output))
            .unwrap_or_else(|| "Starting the checks…".into());
        return body
            .child(mark_line(Mark::Busy, progress, false))
            .child(muted(
                "You can go on meanwhile: Sandhill tells you when every field is checked.",
            ));
    }
    let Some(quality) = page.imaging.quality.as_ref() else {
        return body.child(muted(if ready(page) {
            "Check the Images looks at every field: saturated pixels, focus, uneven light, background, autofluorescence, dim pictures and the microscope’s settings by group. Nothing is measured yet."
        } else {
            "Confirm Your images, Channels and Your samples first: the checks compare the groups."
        }));
    };
    let shown: Vec<ImageCheck> = corrections::shown_quality(page)
        .map(|q| q.checks)
        .unwrap_or_default();
    let warnings = shown
        .iter()
        .filter(|c| c.status == ImageCheckStatus::Warning)
        .count();
    let notes = shown
        .iter()
        .filter(|c| c.status == ImageCheckStatus::Note)
        .count();
    let fixed = corrections::corrections_on(page);
    if let Some(note) = corrections::corrected_note(page) {
        body = body.child(note);
    }
    let left_out = page
        .imaging
        .fields
        .iter()
        .filter(|f| f.exclusion.is_some())
        .count();
    body = body.child(
        view()
            .flex_row()
            .flex_wrap()
            .gap(px(look::GAP_8))
            .child(tile(
                quality.fields_checked.to_string(),
                "fields checked",
                None,
            ))
            .child(tile(
                warnings.to_string(),
                "warnings",
                (warnings > 0).then_some(p.warn),
            ))
            .child(tile(notes.to_string(), "notes", None))
            .child(tile(left_out.to_string(), "left out", None))
            .children((fixed > 0).then(|| tile(fixed.to_string(), "corrections", None))),
    );
    body = body.child(rows(page, a, &shown));
    if page.g.running(Work::Calibrate) {
        let progress = page
            .g
            .running
            .as_ref()
            .and_then(|r| run::progress_line(&r.job.output))
            .unwrap_or_else(|| "Estimating the corrections…".into());
        body = body.child(mark_line(Mark::Busy, progress, false));
    }
    if let Some(card) = corrections::card_for(page, a) {
        body = body.child(card);
    }
    if quality.needs_settings_confirmation {
        body = body.child(plain_tiffs(page, a));
    }
    match page.g.detail {
        Some(Detail::Settings) => body = body.child(settings_by_group(page, quality)),
        Some(Detail::Focus) => {
            if let Some(v) = focus(page, a, quality) {
                body = body.child(v);
            }
        }
        Some(Detail::Autofluorescence) => body = body.child(autofluorescence(page, a, quality)),
        None => {}
    }
    let left: Vec<_> = page
        .imaging
        .fields
        .iter()
        .filter(|f| f.exclusion.is_some())
        .collect();
    if !left.is_empty() {
        let mut list = column().gap(px(look::GAP_4)).child(bold("Left out"));
        for f in left {
            let (restore, id) = (a.restore.clone(), f.id.clone());
            list = list.child(
                row()
                    .child(t(format!(
                        "{} · {}",
                        words::field_place(page.imaging, &f.id),
                        f.exclusion.clone().unwrap_or_default()
                    )))
                    .child(
                        small_button("Use Again", Kind::Plain, !page.sending(), move || {
                            restore(id.clone())
                        })
                        .test_id(&format!("quality-restore-{}", f.id)),
                    ),
            );
        }
        body = body.child(list);
    }
    body.child(corrections::regions_box(page, a))
        .children(history)
}

/// The checks in their drawn order.
fn ordered(checks: &[ImageCheck]) -> Vec<&ImageCheck> {
    let mut checks: Vec<&ImageCheck> = checks.iter().collect();
    checks.sort_by_key(|c| words::check_rank(c.status));
    checks
}

fn rows(page: &Page, a: &Actions, checks: &[ImageCheck]) -> View {
    let p = gp();
    let mut b = view()
        .max_w(px(WIDE + 160.0))
        .rounded(px(look::RADIUS))
        .border(px(look::HAIRLINE))
        .border_color(p.line)
        .overflow_hidden()
        .test_id("quality-rows");
    for (ix, check) in ordered(checks).into_iter().enumerate() {
        let kind = match check.status {
            ImageCheckStatus::Passed => Mark::Ok,
            ImageCheckStatus::Warning => Mark::Warn,
            ImageCheckStatus::Note => Mark::Note,
            ImageCheckStatus::Later => Mark::Later,
        };
        let later = check.status == ImageCheckStatus::Later;
        let name = t(words::check_name(&check.id)).font_weight(FontWeight::SEMIBOLD);
        let named = (check.status != ImageCheckStatus::Passed
            && check.status != ImageCheckStatus::Later)
            .then(|| words::fields_named(page.imaging, &check.fields))
            .flatten();
        let found = view()
            .flex_1()
            .min_w(px(0.0))
            .child(t(check.text.clone()))
            .children(named.map(|n| line(format!("In {n}."), p.muted)));
        let mut r = view()
            .flex_row()
            .items_start()
            .gap(px(look::GAP_8))
            .px(px(look::GAP_8 + 2.0))
            .py(px(look::GAP_6 + 1.0))
            .test_id(&format!("quality-{}", check.id))
            .child(
                view()
                    .w(px(18.0))
                    .flex_none()
                    .mt(px(look::GAP_2))
                    .child(mark(kind)),
            )
            .child(view().w(px(170.0)).flex_none().child(if later {
                name.text_color(p.muted)
            } else {
                name
            }))
            .child(if later { found.opacity(0.75) } else { found })
            .child(buttons(page, a, check));
        if ix > 0 {
            r = r.border_t(px(look::HAIRLINE)).border_t_color(p.line);
        }
        b = b.child(r);
        let correction = match check.id.as_str() {
            "uneven_light" => Some(Correction::FlatField),
            "single_stained_bleed" => Some(Correction::Bleed),
            _ => None,
        };
        if let Some(c) = correction.filter(|c| page.g.areas.undo_ask == Some(*c)) {
            b = b.child(corrections::undo_row(page, a, c));
        }
        if let Some((field_id, reason)) = &page.g.leave_out
            && check.fields.first() == Some(field_id)
        {
            b = b.child(leave_out_row(page, a, field_id, *reason));
        }
    }
    b
}

/// A row's buttons, by its check.
fn buttons(page: &Page, a: &Actions, check: &ImageCheck) -> View {
    let mut b = view()
        .flex_row()
        .flex_none()
        .gap(px(look::GAP_6))
        .justify_end();
    if let Some(phase3) = corrections::buttons(page, a, check) {
        return b.children(phase3);
    }
    let busy = page.sending() || page.g.running.is_some();
    let first = check
        .findings
        .first()
        .map(|f| f.field.clone())
        .or_else(|| check.fields.first().cloned());
    let toggle = |detail: Detail, label: &str, id: &str| {
        let set = a.detail.clone();
        let open = page.g.detail.as_ref() == Some(&detail);
        small_button(
            if open { "Hide" } else { label },
            Kind::Plain,
            true,
            move || set(if open { None } else { Some(detail.clone()) }),
        )
        .test_id(id)
    };
    match (check.id.as_str(), check.status) {
        ("settings", ImageCheckStatus::Warning | ImageCheckStatus::Note) => {
            b = b.child(toggle(
                Detail::Settings,
                "Show the Settings",
                "quality-show-settings",
            ));
        }
        ("focus", ImageCheckStatus::Warning) => {
            b = b.child(toggle(
                Detail::Focus,
                "Show Beside the Sharpest",
                "quality-show-focus",
            ));
        }
        ("autofluorescence", ImageCheckStatus::Warning | ImageCheckStatus::Note) => {
            b = b.child(toggle(
                Detail::Autofluorescence,
                "Show Examples",
                "quality-show-examples",
            ));
        }
        ("saturation" | "uneven_light" | "background" | "dim", ImageCheckStatus::Warning) => {
            if let Some(id) = first.clone() {
                let open = a.open_field.clone();
                b = b.child(
                    small_button("Show", Kind::Plain, true, move || open(id.clone()))
                        .test_id(&format!("quality-show-{}", check.id)),
                );
            }
        }
        _ => {}
    }
    if check.status == ImageCheckStatus::Warning
        && matches!(
            check.id.as_str(),
            "saturation" | "focus" | "uneven_light" | "background"
        )
        && let Some(id) = first
    {
        let ask = a.leave_out_ask.clone();
        b = b.child(
            small_button("Leave Out a Field…", Kind::Plain, !busy, move || {
                ask(id.clone())
            })
            .test_id(&format!("quality-leave-out-{}", check.id)),
        );
    }
    b
}

/// "Leave out P05_T · field 4?", with a reason, Cancel and Leave Out.
pub(super) fn leave_out_row(
    page: &Page,
    a: &Actions,
    field_id: &str,
    reason: Signal<String>,
) -> View {
    let p = gp();
    let (cancel, leave) = (a.leave_out_cancel.clone(), a.leave_out.clone());
    look::on_escape({
        let cancel = cancel.clone();
        move || cancel()
    });
    let id = field_id.to_string();
    row()
        .px(px(look::GAP_8 + 2.0))
        .py(px(look::GAP_6))
        .bg(p.ink(look::ROW_HOVER))
        .child(t(format!(
            "Leave out {}?",
            words::field_place(page.imaging, field_id)
        )))
        .child(
            field(reason, "Why, for the report")
                .w(px(240.0))
                .test_id("quality-reason"),
        )
        .child(
            small_button("Cancel", Kind::Plain, true, move || cancel())
                .test_id("quality-leave-out-cancel"),
        )
        .child(
            small_button("Leave Out", Kind::Danger, true, move || {
                leave(id.clone(), reason.get_untracked())
            })
            .test_id("quality-leave-out-confirm"),
        )
}

/// "The microscope’s settings by group, from the files".
fn settings_by_group(page: &Page, quality: &ImageQuality) -> View {
    let p = gp();
    let groups: Vec<String> = quality
        .settings_by_group
        .iter()
        .flat_map(|s| s.values.keys().cloned())
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    let head = |s: String| t(s).font_weight(FontWeight::SEMIBOLD);
    const SETTING: f32 = 170.0;
    const VALUE: f32 = 170.0;
    let mut header = table_row(true, false).child(cell(Some(SETTING), head("Setting".into())));
    for g in &groups {
        // "Normal (12 fields)": the most fields any setting was read in.
        let fields = quality
            .settings_by_group
            .iter()
            .filter_map(|s| s.values.get(g).map(|v| v.values().sum::<u32>()))
            .max()
            .unwrap_or(0);
        header = header.child(cell(
            Some(VALUE),
            head(format!(
                "{g} ({})",
                words::n(fields as usize, "field", "fields")
            )),
        ));
    }
    header = header.child(cell(Some(24.0), view()));
    let mut b = table_box().child(header);
    for (ix, s) in quality.settings_by_group.iter().enumerate() {
        let name = match s.channel {
            Some(c) => {
                let marker = page
                    .imaging
                    .channel_map
                    .get(c as usize)
                    .map(|m| m.marker.trim().to_string())
                    .filter(|m| !m.is_empty())
                    .unwrap_or_else(|| format!("channel {}", c + 1));
                format!("{} · {marker}", words::setting_name(&s.setting))
            }
            None => words::setting_name(&s.setting),
        };
        let mut r =
            table_row(false, ix % 2 == 1).child(cell(Some(SETTING), t(name).text_color(p.muted)));
        for g in &groups {
            let values = s
                .values
                .get(g)
                .map(|v| {
                    if v.len() == 1 {
                        v.keys()
                            .map(|value| words::setting_value(value))
                            .collect::<String>()
                    } else {
                        v.iter()
                            .map(|(value, n)| format!("{} ({n})", words::setting_value(value)))
                            .collect::<Vec<_>>()
                            .join(", ")
                    }
                })
                .unwrap_or_else(|| "unknown".into());
            r = r.child(cell(Some(VALUE), t(values)));
        }
        r = r.child(cell(
            Some(24.0),
            mark(if s.differs_by_group {
                Mark::Warn
            } else {
                Mark::Ok
            }),
        ));
        b = b.child(r);
    }
    column()
        .gap(px(look::GAP_6))
        .child(bold("The microscope’s settings by group, from the files"))
        .child(scrolling_table(
            b,
            SETTING + VALUE * groups.len() as f32 + 24.0,
        ))
        .child(muted(words::SETTINGS_BY_GROUP_NOTE))
}

/// The blurred field beside the sharpest.
fn focus(page: &Page, a: &Actions, quality: &ImageQuality) -> Option<View> {
    let p = gp();
    let check = quality.checks.iter().find(|c| c.id == "focus")?;
    let finding = check.findings.first()?;
    let score = |v: Option<f64>| v.map(|v| words::signed(v, 2)).unwrap_or_default();
    let sharp = finding.example_field.clone();
    let blurred = column()
        .gap(px(look::GAP_4))
        .child((a.picture)(finding.field.clone(), 300.0, None))
        .child(
            row()
                .gap(px(look::GAP_4))
                .child(mark(Mark::Warn))
                .child(t(words::field_place(page.imaging, &finding.field)))
                .child(line(
                    format!("· blur score {}", score(finding.value)),
                    p.muted,
                )),
        );
    let mut pair = view()
        .flex_row()
        .flex_wrap()
        .gap(px(look::GAP_12))
        .child(blurred);
    if let Some(sharp) = &sharp {
        pair = pair.child(
            column()
                .gap(px(look::GAP_4))
                .child((a.picture)(sharp.clone(), 300.0, None))
                .child(
                    row()
                        .gap(px(look::GAP_4))
                        .child(mark(Mark::Ok))
                        .child(t(format!(
                            "{}, the sharpest",
                            words::field_place(page.imaging, sharp)
                        ))),
                ),
        );
    }
    let (ask, id) = (a.leave_out_ask.clone(), finding.field.clone());
    let keep = a.detail.clone();
    Some(
        column()
            .gap(px(look::GAP_6))
            .child(bold(format!(
                "Out of focus: {}, beside the sharpest field",
                words::field_place(page.imaging, &finding.field)
            )))
            .child(pair)
            .child(muted(format!(
                "The blur score is the slope of the nuclei channel’s power spectrum (CellProfiler’s PowerLogLogSlope). Flagged: well below the experiment’s other fields (their median, less 3 median absolute deviations{}).",
                finding
                    .limit
                    .map(|l| format!(", here {}", words::signed(l, 2)))
                    .unwrap_or_default()
            )))
            .child(
                row()
                    .child(
                        small_button("Leave Out a Field…", Kind::Plain, !page.sending(), move || {
                            ask(id.clone())
                        })
                        .test_id("quality-focus-leave-out"),
                    )
                    .child(
                        small_button("Keep It", Kind::Plain, true, move || keep(None))
                            .test_id("quality-focus-keep"),
                    ),
            ),
    )
}

/// Examples first; the switch off at first and suggested above the mark.
fn autofluorescence(page: &Page, a: &Actions, quality: &ImageQuality) -> View {
    let Some(check) = quality.checks.iter().find(|c| c.id == "autofluorescence") else {
        return view();
    };
    let mut patches = view().flex_row().flex_wrap().gap(px(look::GAP_8));
    let mut shown = 0;
    for finding in &check.findings {
        for point in &finding.points {
            if shown >= 6 {
                break;
            }
            let [x, y] = *point;
            patches = patches.child((a.picture)(
                finding.field.clone(),
                96.0,
                Some([x.saturating_sub(36), y.saturating_sub(36), 72, 72]),
            ));
            shown += 1;
        }
    }
    let where_ = check
        .fields
        .first()
        .map(|f| words::field_place(page.imaging, f))
        .unwrap_or_default();
    let on = page
        .g
        .exclude_autofluorescence
        .unwrap_or(page.imaging.settings.exclude_autofluorescence);
    let confirmed = page
        .g
        .settings_confirmed
        .unwrap_or(page.imaging.settings.settings_confirmed);
    let set = a.quality.clone();
    let suggested = if quality.suggest_exclude_autofluorescence {
        format!("· suggested: above 1% in {where_}. It acts once cells are found.")
    } else {
        "· It acts once cells are found.".into()
    };
    column()
        .gap(px(look::GAP_6))
        .child(bold(format!(
            "Autofluorescence: objects bright in every channel at once{}",
            if where_.is_empty() {
                String::new()
            } else {
                format!(", in {where_}")
            }
        )))
        .children((shown > 0).then_some(patches))
        .child(muted(words::AUTOFLUORESCENCE_NOTE))
        .child(
            row()
                .child(switch(on, move |next| set(confirmed, next)))
                .child(t(words::LEAVE_OUT_BRIGHT))
                .child(line(suggested, gp().muted)),
        )
}

/// The autofluorescence switch.
fn switch(on: bool, change: impl Fn(bool) + 'static) -> View {
    super::toggle(
        on,
        words::LEAVE_OUT_BRIGHT,
        "quality-autofluorescence-switch",
        change,
    )
}

/// Plain TIFFs: the settings can't be checked, so a tick says they match.
fn plain_tiffs(page: &Page, a: &Actions) -> View {
    let confirmed = page
        .g
        .settings_confirmed
        .unwrap_or(page.imaging.settings.settings_confirmed);
    let exclude = page
        .g
        .exclude_autofluorescence
        .unwrap_or(page.imaging.settings.exclude_autofluorescence);
    let set = a.quality.clone();
    column()
        .gap(px(look::GAP_6))
        .child(mark_line(Mark::Warn, words::PLAIN_TIFFS, true))
        .child(
            row()
                .child(tick(
                    Some(confirmed),
                    !page.sending(),
                    words::SAME_SETTINGS,
                    move |on| set(on, exclude),
                ))
                .child(t(words::SAME_SETTINGS)),
        )
        .child(muted(words::PLAIN_TIFFS_NOTE).max_w(px(560.0)))
}

pub fn quality_footer(page: &Page, a: &Actions) -> View {
    if page.g.running(Work::Quality)
        && let Some(f) =
            running_footer(page, a, "Checking the images".into(), "checking the images")
    {
        return f;
    }
    let busy = page.sending() || page.g.running.is_some();
    let check = a.check.clone();
    let again = small_button(
        if page.imaging.quality.is_some() {
            "Check Again"
        } else {
            "Check the Images"
        },
        if page.imaging.quality.is_some() {
            Kind::Plain
        } else {
            Kind::Primary
        },
        ready(page) && !busy,
        move || check(),
    )
    .test_id("quality-check");
    match corrections::shown_quality(page) {
        None if !ready(page) => bar(
            Mark::Warn,
            "Confirm Your images, Channels and Your samples first.".into(),
            vec![again],
        ),
        None => plain_bar(
            "Check every field before anything is measured.".into(),
            vec![again],
        ),
        Some(quality) => {
            let (ok, message) = words::quality_footer(&quality);
            // The next step not skipped: Find the cells, or Positive areas
            // when only vessels are measured. A warning looked at doesn't
            // stop it ("look at each, then continue").
            let next = [GuidedStepId::FindCells, GuidedStepId::PositiveAreas]
                .into_iter()
                .find(|id| super::super::skipped(page.analysis, *id).is_none())
                .unwrap_or(GuidedStepId::FindCells);
            let open = a.open.clone();
            bar(
                if ok { Mark::Ok } else { Mark::Warn },
                message,
                vec![
                    again,
                    small_button("Continue", Kind::Primary, !busy, move || open(next))
                        .test_id("guided-continue"),
                ],
            )
        }
    }
}
