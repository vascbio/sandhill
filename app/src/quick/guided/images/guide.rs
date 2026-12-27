//! The immunofluorescence steps inside the Guide's frame
//! (`quick::guided::view`): the rail's rows (a vessels-only analysis's
//! cell steps faint and skipped), each step's page and footer, and the
//! buttons' actions on the workbench.

use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_link::LOCAL;
use sandhill_proto::{GuidedStatus, GuidedStep, GuidedStepId, ImageChannelUse, ImageSampleUnit};

use super::view::{self as pages, Actions, Page};
use super::{Detail, area_facts, words};
use crate::look;
use crate::quick::guided::view::Shown;
use crate::quick::view::{gp, line};
use crate::workbench::{Workbench, now_ms};

/// Runs `f` with the page values for this drawing.
pub fn with_page<R>(s: &Shown, f: impl FnOnce(&Page) -> R) -> Option<R> {
    let imaging = s.analysis.imaging.as_deref()?;
    let g = s.wb.guide.images.get();
    let device = crate::welcome::host_label(&s.wb.host);
    let page = Page {
        analysis: &s.analysis,
        imaging,
        g: &g,
        device: &device,
        server: s.wb.host != LOCAL,
        now_ms: now_ms(),
        wide: s.notes_beside(),
        html: pages::HtmlRun {
            html: s
                .q
                .report
                .as_ref()
                .and_then(|r| r.rendered.clone())
                .or_else(|| {
                    crate::quick::guided::step(&s.analysis, GuidedStepId::Report)?
                        .outputs
                        .iter()
                        .find(|f| f.ends_with(".html"))
                        .cloned()
                }),
            making: s.q.busy.clone(),
            error: s.q.error.clone(),
        },
    };
    Some(f(&page))
}

/// A step's line on the rail, and how its mark shows.
pub fn rail_line(s: &Shown, step: &GuidedStep) -> Option<(GuidedStatus, String)> {
    with_page(s, |page| {
        let imaging = page.imaging;
        if step.status == GuidedStatus::OutOfDate {
            return (step.status, "Out of date: continue it again".into());
        }
        let done = crate::quick::guided::finished(step.status);
        match step.id {
            GuidedStepId::Images => (step.status, pages::images_rail(page)),
            GuidedStepId::Channels if done => (
                step.status,
                words::markers(imaging).unwrap_or_else(|| words::CHANNELS_PURPOSE.into()),
            ),
            GuidedStepId::Channels => (step.status, words::CHANNELS_PURPOSE.into()),
            GuidedStepId::Samples if done => {
                let s = &imaging.samples;
                let rows: Vec<_> = s
                    .rows
                    .iter()
                    .filter(|r| r.keep)
                    .map(|r| (r.sample.clone(), r.factors.clone()))
                    .collect();
                let mut summary = words::samples_summary(
                    &rows,
                    s.group_factor.as_deref(),
                    s.batch_factor.as_deref(),
                    s.unit,
                );
                if let Some(end) = summary.find(" (") {
                    let rest = summary[end..]
                        .find(')')
                        .map(|close| summary[end + close + 1..].to_string())
                        .unwrap_or_default();
                    summary.truncate(end);
                    summary.push_str(&rest);
                }
                (step.status, summary)
            }
            GuidedStepId::Samples => (step.status, words::SAMPLES_PURPOSE.into()),
            GuidedStepId::ImageQuality => match pages::corrections::shown_quality(page) {
                Some(q) => {
                    let q = &q;
                    let (warnings, _) = words::quality_counts(q);
                    // Regions named before measuring show here (`r-rail`).
                    let mut names: Vec<String> = Vec::new();
                    for r in super::area_facts::regions(page.analysis) {
                        if !r.exclude && !names.contains(&r.name) {
                            names.push(r.name);
                        }
                    }
                    let mut line = words::quality_rail(q);
                    if !names.is_empty() {
                        line = format!("{line} · Regions: {}", names.join(", "));
                    }
                    (
                        if warnings > 0 {
                            GuidedStatus::Warning
                        } else if step.status == GuidedStatus::Warning {
                            // Every warning corrected.
                            GuidedStatus::Done
                        } else {
                            step.status
                        },
                        line,
                    )
                }
                None => (step.status, words::QUALITY_PURPOSE.into()),
            },
            GuidedStepId::FindCells => (
                step.status,
                pages::find_rail(page).unwrap_or_else(|| words::FIND_PURPOSE.into()),
            ),
            GuidedStepId::CheckCells => (
                step.status,
                pages::check_rail(page).unwrap_or_else(|| words::CHECK_PURPOSE.into()),
            ),
            GuidedStepId::PositiveCells => (
                step.status,
                pages::positive_rail(page).unwrap_or_else(|| words::POSITIVE_PURPOSE.into()),
            ),
            GuidedStepId::PositiveAreas => (
                step.status,
                pages::areas_rail(page).unwrap_or_else(|| {
                    words::areas_purpose(area_facts::measured(page.analysis)).into()
                }),
            ),
            GuidedStepId::CompareGroups => (
                step.status,
                pages::compare_rail(page).unwrap_or_else(|| words::COMPARE_PURPOSE.into()),
            ),
            GuidedStepId::Report => (
                step.status,
                pages::report_rail(page).unwrap_or_else(|| words::REPORT_PURPOSE.into()),
            ),
            _ => (step.status, String::new()),
        }
    })
}

/// A step skipped on purpose (a vessels-only analysis's cell steps): its
/// number and name faint with "Skipped", never opened from the rail. When
/// its page is the one shown (opened before Measure changed), it is raised
/// like any shown step, and the page says the same.
pub fn skipped_row(
    ix: usize,
    id: GuidedStepId,
    summary: &'static str,
    tip: String,
    shown: bool,
) -> View {
    let p = gp();
    let faint = p.faint;
    let row = view()
        .flex_row()
        .items_start()
        .gap(px(look::GAP_8))
        .p(px(look::GAP_6))
        .min_h(move || px(look::row()))
        .test_id(&format!("guided-step-{}", ix + 1))
        .tooltip(look::tip(&tip))
        .child(
            view().w(move || px(look::icon())).items_center().child(
                view()
                    .size(move || px(look::icon_small()))
                    .rounded_full()
                    .border_1()
                    .border_color(faint),
            ),
        )
        .child(
            view()
                .flex_col()
                .flex_1()
                .min_w(px(0.0))
                .child(line(format!("{} {}", ix + 1, id.label()), p.muted).number_of_lines(1))
                .child(line(summary, faint).number_of_lines(1)),
        );
    if shown {
        look::selected(row.rounded(px(look::CONTROL_RADIUS)))
    } else {
        row
    }
}

/// The open step's page.
pub fn body(s: &Shown, step: &GuidedStep) -> Option<View> {
    let a = actions(&s.wb);
    let history = crate::quick::guided::ai_work::history(step, &s.wb);
    with_page(s, |page| match step.id {
        GuidedStepId::Images => pages::images_body(page, &a),
        GuidedStepId::Channels => pages::channels_body(page, &a),
        GuidedStepId::Samples => pages::samples_body(page, &a),
        GuidedStepId::ImageQuality => pages::quality_body(page, &a, history),
        GuidedStepId::FindCells => pages::find_body(page, &a, history),
        GuidedStepId::CheckCells => pages::check_body(page, &a),
        GuidedStepId::PositiveCells => pages::positive_body(page, &a),
        GuidedStepId::PositiveAreas => pages::areas_body(page, &a),
        GuidedStepId::CompareGroups => pages::compare_body(page, &a, history),
        GuidedStepId::Report => {
            pages::report_body(page, &a).children(crate::quick::guided::ai_work::figures(&s.wb))
        }
        _ => view(),
    })
}

/// The open step's footer.
pub fn footer(s: &Shown, step: &GuidedStep) -> Option<View> {
    let a = actions(&s.wb);
    with_page(s, |page| match step.id {
        GuidedStepId::Images => pages::images_footer(page, &a),
        GuidedStepId::Channels => pages::channels_footer(page, &a),
        GuidedStepId::Samples => pages::samples_footer(page, &a),
        GuidedStepId::ImageQuality => pages::quality_footer(page, &a),
        GuidedStepId::FindCells => pages::find_footer(page, &a),
        GuidedStepId::CheckCells => pages::check_footer(page, &a),
        GuidedStepId::PositiveCells => pages::positive_footer(page, &a),
        GuidedStepId::PositiveAreas => pages::areas_footer(page, &a),
        GuidedStepId::CompareGroups => pages::compare_footer(page, &a),
        GuidedStepId::Report => pages::report_footer(page, &a),
        _ => view(),
    })
}

/// The pages' buttons, on this workbench.
pub fn actions(wb: &Workbench) -> Actions {
    let w = |f: fn(&Workbench)| -> pages::Act {
        let wb = wb.clone();
        Rc::new(move || f(&wb))
    };
    let wb1 = wb.clone();
    let wb2 = wb.clone();
    let wb3 = wb.clone();
    let wb4 = wb.clone();
    let wb5 = wb.clone();
    let wb6 = wb.clone();
    let wb7 = wb.clone();
    let wb8 = wb.clone();
    let wb9 = wb.clone();
    let wb10 = wb.clone();
    let wb11 = wb.clone();
    let wb12 = wb.clone();
    let wb13 = wb.clone();
    let wb14 = wb.clone();
    let wb15 = wb.clone();
    let wb16 = wb.clone();
    let wb17 = wb.clone();
    let wb18 = wb.clone();
    let wb19 = wb.clone();
    let wb20 = wb.clone();
    let wb21 = wb.clone();
    let wb22 = wb.clone();
    let wb23 = wb.clone();
    let wb24 = wb.clone();
    let wb25 = wb.clone();
    Actions {
        make: w(Workbench::images_make),
        read: w(Workbench::images_read),
        check: w(Workbench::images_check),
        stop_ask: Rc::new(move |on| {
            wb1.guide.images.update(|g| {
                if let Some(r) = g.running.as_mut() {
                    r.stop_asked = on;
                }
            })
        }),
        stop: w(Workbench::images_stop),
        show_log: w(Workbench::images_show_log),
        retry_review: Rc::new(move || {
            wb2.guide.images.update(|g| g.failed = None);
            wb2.images_plan(false);
        }),
        review_command: Rc::new(move || {
            wb3.guide
                .images
                .update(|g| g.show_command = !g.show_command)
        }),
        review_all: Rc::new(move || wb4.guide.images.update(|g| g.show_all = !g.show_all)),
        allow: Rc::new(move |on| wb5.guide.images.update(|g| g.allow_node = on)),
        confirm: Rc::new(move |then| wb6.images_confirm(then)),
        open: Rc::new(move |id| wb7.guided_open(id)),
        choice: Rc::new(move |choice| wb8.images_edit(|d| d.field_choice = choice)),
        projection: Rc::new(move |projection| wb9.images_edit(|d| d.projection = projection)),
        each_field: Rc::new(move |on| {
            wb10.guide.images.update(|g| {
                if let Some(d) = g.draft.as_mut() {
                    d.each_field = on;
                }
            })
        }),
        role: Rc::new(move |ix, role| {
            wb11.guide.images.with_untracked(|g| {
                if let Some(row) = g.draft.as_ref().and_then(|d| d.rows.get(ix)) {
                    row.role_now.set(role);
                }
            });
            // Saved at once once the samples are confirmed.
            wb11.images_edit(|_| {});
        }),
        use_sample: Rc::new(move |ix, on| wb12.images_use_sample(ix, on)),
        delete_ask: Rc::new(move |on| wb13.guide.images.update(|g| g.delete_asked = on)),
        delete: w(Workbench::images_delete_displays),
        open_field: Rc::new(move |field| wb14.images_open_field(field)),
        picture: {
            let wb = wb15;
            Rc::new(move |field, width, crop| wb.images_picture(field, width, crop))
        },
        channel_use: Rc::new(move |ix, use_as: ImageChannelUse| {
            wb16.images_edit_channel(ix, |row| row.use_as = use_as)
        }),
        channels_all: {
            let wb = wb.clone();
            Rc::new(move |on| wb.guide.images.update(|g| g.channels_all = on))
        },
        channel_colour: Rc::new(move |ix, colour| {
            wb17.images_edit_channel(ix, |row| row.colour = colour)
        }),
        save_channels: w(Workbench::images_save_channels),
        unit: Rc::new(move |unit: ImageSampleUnit| {
            wb18.images_edit_samples(|d| d.unit = Some(unit))
        }),
        keep: Rc::new(move |ix, on| {
            wb19.images_edit_samples(|d| {
                if let Some(row) = d.rows.get_mut(ix) {
                    row.1 = on;
                }
            })
        }),
        add_factor: w(Workbench::images_add_factor),
        group: Rc::new(move |ix| {
            wb20.images_edit_samples(|d| {
                d.group = ix;
                if d.pairs == ix {
                    d.pairs = None;
                }
            })
        }),
        pairs: Rc::new(move |ix| {
            wb21.images_edit_samples(|d| {
                d.pairs = ix;
                if d.group == ix {
                    d.group = None;
                }
            })
        }),
        choose_sheet: w(Workbench::images_choose_sheet),
        open_table: Rc::new(move || {
            wb22.open_file(sandhill_proto::IMAGE_SAMPLES.to_string());
        }),
        save_samples: w(Workbench::images_save_samples),
        detail: Rc::new(move |detail: Option<Detail>| {
            wb23.guide.images.update(|g| g.detail = detail)
        }),
        leave_out_ask: Rc::new(move |field| wb24.images_ask_leave_out(field)),
        leave_out: {
            let wb = wb25.clone();
            Rc::new(move |field, reason| {
                let reason = reason.trim().to_string();
                let reason = if reason.is_empty() {
                    "Left out in Image quality.".to_string()
                } else {
                    reason
                };
                wb.images_exclusion(field, Some(reason));
            })
        },
        leave_out_cancel: {
            let wb = wb25.clone();
            Rc::new(move || wb.guide.images.update(|g| g.leave_out = None))
        },
        restore: {
            let wb = wb25.clone();
            Rc::new(move |field| wb.images_exclusion(field, None))
        },
        quality: {
            let wb = wb25.clone();
            Rc::new(move |confirmed, exclude| wb.images_save_quality(confirmed, exclude))
        },
        without_brightness: w(Workbench::images_without_brightness),
        change_folder: w(Workbench::images_change_folder),
        endings_ask: {
            let wb = wb25.clone();
            Rc::new(move |now: Option<String>| {
                let field = now.map(|text| wb.in_window(|| signal(text)));
                wb.guide.images.update(|g| g.endings = field);
            })
        },
        endings: {
            let wb = wb25.clone();
            Rc::new(move |endings| wb.images_read_with_endings(endings))
        },
        factor_value: {
            let wb = wb25.clone();
            Rc::new(move |row, col, value| wb.images_factor_value(row, col, value))
        },
        factor_typing: Rc::new(move |cell| wb25.images_factor_typing(cell)),
        cells: pages::Do(Some(wb.clone())),
    }
}
