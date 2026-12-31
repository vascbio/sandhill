//! The Report (drawn as `r-page`, `r-paper`, `r-pick`; question 517): one
//! Quarto document with every step's figures, tables and methods, and the
//! pictures for the paper: by default the field nearest each group's
//! median, each channel with the same range in every group. Choose Other
//! Fields… picks them by eye, and the report then says so.

use nsh_core::prelude::*;
use sandhill_proto::{GuidedStatus, GuidedStepId, ImageRole};

use super::super::area_facts;
use super::super::facts::{self, Panel, ReportFacts};
use super::super::{Work, run, words};
use super::{Actions, Mark, Page, WIDE, bar, makes, mark_line, muted, plain_bar, running_footer};
use crate::images::small::Paper;
use crate::look;
use crate::quick::guided::fitted::{Fitted, col, said};
use crate::quick::guided::reads::view::{table_box, table_frame, table_row, title};
use crate::quick::guided::view::{bold, column, prose, row, t};
use crate::quick::view::{gp, line, pill, small_button};
use crate::welcome::widgets::Kind;

const PROSE: &str = "One document with every step’s figures, tables and methods, and the pictures for the paper. Its code is folded away: a click shows it.";

const MAKES: &[(&str, &[(&str, &str)])] = &[(
    "Files",
    &[
        (
            "Quarto report",
            "Keep the analysis, figures and methods in one editable document, with areas, vessels, regions and the corrections when they were measured.",
        ),
        (
            "HTML report",
            "A version you can open in a browser or share.",
        ),
        (
            "Methods",
            "The methods paragraph on its own, ready for a paper.",
        ),
        (
            "Pictures for the paper",
            "TIFF, PNG and PDF at full resolution, with the ranges in the report.",
        ),
    ],
)];

/// With vessels measured, the pictures can carry their outlines.
const MAKES_VESSELS: &[(&str, &[(&str, &str)])] = &[(
    "Files",
    &[
        (
            "Quarto report",
            "Keep the analysis, figures and methods in one editable document, with areas, vessels, regions and the corrections when they were measured.",
        ),
        (
            "HTML report",
            "A version you can open in a browser or share.",
        ),
        (
            "Methods",
            "The methods paragraph on its own, ready for a paper.",
        ),
        (
            "Pictures for the paper",
            "TIFF, PNG and PDF at full resolution, with vessel outlines as a choice.",
        ),
    ],
)];

fn makes_for(page: &Page) -> View {
    makes(if area_facts::measured_vessels(page.analysis).is_empty() {
        MAKES
    } else {
        MAKES_VESSELS
    })
}

/// The Methods of the report just written, word for word: every finished
/// step's in order, with phase 3 the corrections, tissue, areas, vessels and
/// regions too, an AI's notebooks first and its runs last. This step's own,
/// on the pictures for the paper, is in the Methods file only (Juanjose,
/// 2026-12-23).
pub fn methods_text(analysis: &sandhill_proto::GuidedAnalysis) -> String {
    let ai = facts::report(analysis).ai_methods;
    let steps = analysis
        .steps
        .iter()
        .filter(|s| s.id != GuidedStepId::Report && crate::quick::guided::finished(s.status))
        .filter_map(|s| s.methods.as_deref());
    ai.notebooks
        .as_deref()
        .into_iter()
        .chain(steps)
        .chain(ai.assisted.as_deref())
        .map(str::trim)
        .filter(|m| !m.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// "Methods, as the report writes them" (`r-page`). They are put together
/// from the steps, so none once a step has run after the report was written.
fn methods_box(page: &Page) -> Option<View> {
    crate::quick::guided::step(page.analysis, GuidedStepId::Report)
        .filter(|s| crate::quick::guided::finished(s.status))?;
    let text = methods_text(page.analysis);
    (!text.is_empty()).then(|| {
        table_frame()
            .selectable(true)
            .selection_color(look::text_highlight)
            .p(px(look::GAP_8))
            .gap(px(look::GAP_4))
            .max_w(px(WIDE))
            .test_id("report-methods")
            .child(bold("Methods, as the report writes them".to_string()))
            .child(muted(text))
    })
}

fn ready(page: &Page) -> bool {
    if page.g.cells.dab_bands.is_some() {
        return crate::quick::guided::finished(
            page.status(sandhill_proto::GuidedStepId::PositiveCells),
        );
    }
    !facts::compare(page.analysis).tests.is_empty()
}

/// Under Open the Methods: what only that file has.
const METHODS_FILE: &str = "How the pictures for the paper were made, with each channel’s brightness limits, is in the Methods file, not in the report.";

/// Each kept sample field's group, by the group column of Your samples.
fn group_of(page: &Page, field: &str) -> Option<String> {
    let s = &page.imaging.samples;
    let g = s.group_factor.as_ref()?;
    let f = page.imaging.fields.iter().find(|f| f.id == field)?;
    s.rows
        .iter()
        .find(|r| r.sample == f.sample)
        .and_then(|r| r.factors.get(g).cloned())
}

pub fn report_body(page: &Page, a: &Actions) -> View {
    let p = gp();
    let c = &page.g.cells;
    let mut body = column()
        .gap(px(look::GAP_8))
        .test_id("report")
        .child(title("Report"))
        .child(prose(if c.dab_bands.is_some() {
            "Manual grades, patient scores and any completed comparisons. Research use only."
        } else {
            PROSE
        }));
    if let Some(error) = page.g.error.as_ref().or(page.html.error.as_ref()) {
        body = body.child(line(error.clone(), p.err).max_w(px(WIDE)));
    }
    let ready = ready(page);
    if !ready {
        body = body.child(muted(if c.dab_bands.is_some() {
            "Save the manual scores first."
        } else {
            "Compare the groups first: the report gathers every step."
        }));
        // The one already written can still be read.
        if page.analysis.report_file.is_none() {
            return body;
        }
    }
    if page.g.running(Work::Report) {
        let progress = page
            .g
            .running
            .as_ref()
            .and_then(|r| run::progress_line(&r.job.output))
            .unwrap_or_else(|| "Writing the report…".into());
        return body
            .child(mark_line(Mark::Busy, progress, false))
            .child(muted("You can go on meanwhile."));
    }
    if let Some((Work::Report, log)) = &page.g.failed {
        body = body
            .child(mark_line(
                Mark::No,
                "Writing the report stopped before the end.",
                true,
            ))
            .children((!log.is_empty()).then(|| muted(log.clone())));
    }
    if c.dab_bands.is_some() {
        if let Some(file) = page.analysis.report_file.clone() {
            let open = a.cells.open_file(file);
            body = body.child(
                row().child(
                    small_button("Open report", Kind::Plain, true, move || open())
                        .test_id("report-open"),
                ),
            );
        }
        if let Some(path) = page
            .analysis
            .steps
            .iter()
            .find(|s| s.id == sandhill_proto::GuidedStepId::PositiveCells)
            .and_then(|s| s.facts["patients_table"].as_str())
        {
            let open = a.cells.open_file(path.to_owned());
            body = body.child(row().child(small_button(
                "Open patient table",
                Kind::Plain,
                ready,
                move || open(),
            )));
        }
        return body;
    }
    if ready && c.choose.is_some() {
        return body.child(choose(page, a));
    }
    let report = facts::report(page.analysis);
    let written = page.analysis.report_file.clone();
    match written {
        None => body
            .child(muted(
                "Write the Report gathers every step and chooses the pictures for the paper: the field nearest each group’s median.",
            ))
            .child(makes_for(page)),
        Some(file) => {
            let open = a.cells.open_file(file.clone());
            let mut buttons = row().child(
                small_button(&format!("Open {}", file_name(&file)), Kind::Plain, true, move || open())
                    .test_id("report-open"),
            );
            if let Some(methods) = report.methods_file.clone() {
                let open = a.cells.open_file(methods);
                buttons = buttons.child(
                    small_button("Open the Methods", Kind::Plain, true, move || open())
                        .test_id("report-open-methods"),
                );
            }
            if let Some(html) = page.html.html.clone() {
                let show = a.cells.reveal(html);
                buttons = buttons.child(
                    small_button("Show the HTML in Finder", Kind::Plain, true, move || show())
                        .test_id("report-show-html"),
                );
            }
            body = body
                .child(t(format!("Wrote {}.", file_name(&file))))
                .child(buttons);
            if report.methods_file.is_some() {
                body = body.child(muted(METHODS_FILE).max_w(px(WIDE)));
            }
            body = body.children(methods_box(page));
            for b in &report.bleed_through {
                body = body.child(mark_line(
                    Mark::Warn,
                    format!(
                        "The report says beside each result it touches: {}",
                        super::check::bleed_line(b)
                    ),
                    true,
                ));
            }
            body.child(paper(page, a, &report)).child(makes_for(page))
        }
    }
}

fn file_name(path: &str) -> String {
    path.rsplit('/').next().unwrap_or(path).to_string()
}

/// The pictures for the paper: each group's field, and each channel's
/// range in both groups.
fn paper(page: &Page, a: &Actions, report: &ReportFacts) -> View {
    if report.panels.is_empty() {
        return view();
    }
    let busy = page.sending() || page.g.running.is_some();
    let choose = a.cells.act(|wb| {
        wb.guide
            .images
            .update(|g| g.cells.choose = Some(Vec::new()))
    });
    let pictures = paper_grid(page, a, &report.panels);
    let why = match report.selection.as_deref() {
        Some("by_eye") => "Chosen by eye; the report says so.".to_string(),
        _ => format!(
            "The field closest to each group’s median{}.",
            report
                .representative_measure
                .as_deref()
                .and_then(|m| measure_label(page, m))
                .map(|m| format!(" ({m})"))
                .unwrap_or_default()
        ),
    };
    // Each channel's range, the same in every group.
    let mut ranges = Fitted::new(vec![
        col("Channel", 140.0),
        col("Range, every group", 180.0),
        col("Shown as", 200.0),
    ]);
    if let Some(first) = report.panels.first() {
        for (i, ch) in first.channels.iter().enumerate() {
            let range = ch
                .range
                .as_ref()
                .map(|r| {
                    format!(
                        "{} to {}",
                        crate::quick::guided::count(r.low.max(0.0).round() as u64),
                        crate::quick::guided::count(r.high.max(0.0).round() as u64)
                    )
                })
                .unwrap_or_else(|| "—".into());
            ranges.row(
                table_row(false, i % 2 == 1),
                vec![
                    said(ch.marker.clone()),
                    said(range),
                    said("grey; its colour in the merge"),
                ],
            );
        }
    }
    column()
        .gap(px(look::GAP_6))
        .test_id("report-paper")
        .child(
            row()
                .child(t("Pictures for the paper").font_weight(FontWeight::MEDIUM))
                .child(
                    small_button("Choose Other Fields…", Kind::Plain, !busy && ready(page), move || {
                        choose()
                    })
                        .test_id("report-choose"),
                ),
        )
        .child(pictures)
        .child(muted(why))
        .children(vessel_choice(page, a, report))
        .child(ranges.draw(table_box().test_id("report-ranges"), 0.0))
        .child(muted(format!(
            "Each channel in grey with the same range in every group, and the merge. Saved with {} as TIFF and PNG at full resolution, and as PDF, in results/figures/. Brightness here never changes a number.",
            scale_bars(report)
        )))
}

/// "a 20 µm scale bar", as it is on the saved pictures; "scale bars of 20
/// and 50 µm" where the fields' sizes differ.
fn scale_bars(report: &ReportFacts) -> String {
    let mut lengths: Vec<f64> = report.panels.iter().filter_map(|p| p.scale_um).collect();
    lengths.sort_by(f64::total_cmp);
    lengths.dedup();
    let lengths: Vec<String> = lengths.iter().map(f64::to_string).collect();
    match lengths.as_slice() {
        [] => "a scale bar".into(),
        [one] => format!("a {one} µm scale bar"),
        more => {
            let more: Vec<&str> = more.iter().map(String::as_str).collect();
            format!("scale bars of {} µm", words::and_list(&more))
        }
    }
}

/// Vessel outlines on the pictures, as a choice: a tick for one vessel
/// marker, pills for several. A change is used when the report is
/// written again.
fn vessel_choice(page: &Page, a: &Actions, report: &ReportFacts) -> Option<View> {
    let measured = area_facts::measured_vessels(page.analysis);
    if measured.is_empty() {
        return None;
    }
    let chosen = area_facts::report_vessels(page.analysis, page.g.areas.report_vessels);
    let written = report.panels.iter().find_map(|p| p.vessel_channel);
    let mut v = column().gap(px(look::GAP_4)).test_id("report-vessels");
    if let [(c, name)] = measured.as_slice() {
        let (on, off) = (
            a.cells.report_vessels(Some(*c)),
            a.cells.report_vessels(None),
        );
        v = v.child(
            crate::welcome::widgets::checkbox(
                chosen.is_some(),
                &format!("{name}’s vessel outlines on the pictures"),
                move |v| if v { on() } else { off() },
            )
            .test_id("report-vessels-tick"),
        );
    } else {
        let mut pills = row().child(t("Vessel outlines"));
        let none = a.cells.report_vessels(None);
        pills = pills.child(pill("None", chosen.is_none(), move || none()));
        for (c, name) in &measured {
            let pick = a.cells.report_vessels(Some(*c));
            pills = pills.child(pill(name, chosen == Some(*c), move || pick()));
        }
        v = v.child(pills);
    }
    if chosen != written {
        v = v.child(muted("Write Again to draw the pictures this way."));
    }
    Some(v)
}

/// The grid of pictures for the paper (Q522): a row per chosen field,
/// each channel in grey at its range, then the merge with the scale bar;
/// the channels named above their column.
fn paper_grid(page: &Page, a: &Actions, panels: &[Panel]) -> View {
    let p = gp();
    let Some(first) = panels.first() else {
        return view();
    };
    let columns = first.channels.len() + 1;
    let size = paper_picture_size(columns);
    let gap = look::GAP_6;
    let mut heads = row()
        .gap(px(gap))
        .child(view().w(px(PAPER_LABEL)).flex_none());
    for ch in &first.channels {
        heads = heads.child(view().w(px(size)).flex_none().child(t(ch.marker.clone())));
    }
    heads = heads.child(view().w(px(size)).flex_none().child(t("Merge")));
    let mut grid = column()
        .gap(px(gap))
        .test_id("report-paper-grid")
        .child(heads);
    for panel in panels {
        let ranges: Vec<_> = panel
            .channels
            .iter()
            .filter_map(|c| Some((c.source?, c.range?)))
            .collect();
        let mut pictures = row().gap(px(gap)).items_start().child(
            column()
                .w(px(PAPER_LABEL))
                .flex_none()
                .gap(px(look::GAP_2))
                .child(t(panel.name.clone()).font_weight(FontWeight::MEDIUM))
                .child(line(
                    words::field_place(page.imaging, &panel.field),
                    p.muted,
                )),
        );
        for ch in &panel.channels {
            pictures = pictures.child(match ch.source {
                Some(source) => a.cells.paper(
                    panel.field.clone(),
                    size,
                    Paper {
                        grey: Some(source),
                        ranges: ranges.clone(),
                        scale_bar: false,
                    },
                ),
                None => super::black(size),
            });
        }
        pictures = pictures.child(a.cells.paper_with(
            panel.field.clone(),
            size,
            Paper {
                grey: None,
                ranges,
                scale_bar: true,
            },
            panel.vessel_channel,
        ));
        grid = grid.child(pictures);
    }
    grid
}

/// The pictures' column of names.
const PAPER_LABEL: f32 = 100.0;

/// Each picture's width for `columns` pictures in a row, the names before
/// them, inside the page's width (at most 130 points).
fn paper_picture_size(columns: usize) -> f32 {
    let columns = columns.max(1) as f32;
    let room = WIDE - PAPER_LABEL - look::GAP_6 * columns;
    (room / columns).floor().min(130.0)
}

/// Choose Other Fields…: one field a group, by eye.
fn choose(page: &Page, a: &Actions) -> View {
    let picked = page.g.cells.choose.clone().unwrap_or_default();
    let mut groups: Vec<(String, Vec<String>)> = Vec::new();
    for f in page
        .imaging
        .fields
        .iter()
        .filter(|f| f.role == ImageRole::Sample && f.exclusion.is_none())
    {
        let g = group_of(page, &f.id).unwrap_or_else(|| "Samples".into());
        match groups.iter_mut().find(|(n, _)| *n == g) {
            Some((_, list)) => list.push(f.id.clone()),
            None => groups.push((g, vec![f.id.clone()])),
        }
    }
    let mut v = column()
        .gap(px(look::GAP_8))
        .test_id("report-pick")
        .child(muted(
            "Pick one field for each group. Picked by hand is recorded: the report then says the pictures were chosen by eye.",
        ));
    for (group, fields) in &groups {
        let mut strip = view().flex_row().flex_wrap().gap(px(look::GAP_6));
        for id in fields.iter().take(12) {
            let on = picked.contains(id);
            let (id2, members) = (id.clone(), fields.clone());
            let toggle = a.cells.act(move |wb| {
                let id = id2.clone();
                let members = members.clone();
                wb.guide.images.update(|g| {
                    if let Some(list) = g.cells.choose.as_mut() {
                        list.retain(|f| !members.contains(f));
                        list.push(id);
                    }
                })
            });
            strip = strip.child(
                view()
                    .p(px(2.0))
                    .rounded(px(look::CONTROL_RADIUS))
                    .border_2()
                    .border_color(move || {
                        if on {
                            look::accent_mark()
                        } else {
                            look::both_a(0, 0.0, 0, 0.0)
                        }
                    })
                    .on_press(move || toggle())
                    .child(a.cells.outlined(id.clone(), 84.0, None, None)),
            );
        }
        v = v.child(
            column()
                .gap(px(look::GAP_2))
                .child(t(group.clone()).font_weight(FontWeight::MEDIUM))
                .child(strip),
        );
    }
    v
}

pub fn report_footer(page: &Page, a: &Actions) -> View {
    if page.g.running(Work::Report)
        && let Some(f) = running_footer(page, a, "Writing the report".into(), "writing the report")
    {
        return f;
    }
    let busy = page.sending() || page.g.running.is_some();
    let write = a.cells.act(|wb| wb.images_report());
    if !ready(page) {
        return bar(
            Mark::Warn,
            if page.g.cells.dab_bands.is_some() {
                "Save the manual scores first."
            } else {
                "Compare the groups first."
            }
            .into(),
            vec![
                small_button("Write the Report", Kind::Primary, false, || {})
                    .test_id("report-write"),
            ],
        );
    }
    if let Some(picked) = &page.g.cells.choose {
        let cancel = a
            .cells
            .act(|wb| wb.guide.images.update(|g| g.cells.choose = None));
        return plain_bar(
            format!("{} picked.", words::n(picked.len(), "field", "fields")),
            vec![
                small_button("Cancel", Kind::Plain, true, move || cancel())
                    .test_id("report-pick-cancel"),
                small_button(
                    "Use These Fields",
                    Kind::Primary,
                    !busy && !picked.is_empty(),
                    move || write(),
                )
                .test_id("report-pick-use"),
            ],
        );
    }
    if page.analysis.report_file.is_some() {
        let make = a.cells.make_html();
        let making = page.html.making.is_some();
        // Out of date, only Write Again: Make the HTML doesn't draw the
        // pictures for the paper, and writes the report without them.
        let stale = page.status(GuidedStepId::Report) == GuidedStatus::OutOfDate;
        return bar(
            match (making, stale) {
                (true, _) => Mark::Busy,
                (false, true) => Mark::Again,
                (false, false) => Mark::Ok,
            },
            match (making, stale) {
                (true, _) => "Making the HTML with Quarto".into(),
                (false, true) => crate::quick::guided::REPORT_AGAIN.into(),
                (false, false) => "Written".into(),
            },
            vec![
                small_button(
                    "Make the HTML",
                    Kind::Plain,
                    !busy && !making && !stale,
                    move || make(),
                )
                .test_id("report-make-html"),
                small_button(
                    "Write Again",
                    if stale { Kind::Primary } else { Kind::Plain },
                    !busy && !making,
                    move || write(),
                )
                .test_id("report-write"),
            ],
        );
    }
    plain_bar(
        "Gathers every step into one document.".into(),
        vec![
            small_button("Write the Report", Kind::Primary, !busy, move || write())
                .test_id("report-write"),
        ],
    )
}

/// The rail's line for the Report.
pub fn report_rail(page: &Page) -> Option<String> {
    page.analysis
        .report_file
        .as_ref()
        .map(|f| format!("{} written", file_name(f)))
}

/// A measure's name as Compare groups shows it ("Ki67-positive share"),
/// from its ID (`positive_1`); none when no step has named it.
pub fn measure_label(page: &Page, id: &str) -> Option<String> {
    let compared = facts::compare(page.analysis);
    compared
        .tests
        .iter()
        .find(|t| t.measure == id)
        .map(|t| t.label.clone())
        .or_else(|| match &page.g.cells.plan {
            Some(Ok(plan)) => plan
                .measures
                .iter()
                .find(|m| m.id == id)
                .map(|m| m.label.clone()),
            _ => None,
        })
        .filter(|l| !l.trim().is_empty())
}
