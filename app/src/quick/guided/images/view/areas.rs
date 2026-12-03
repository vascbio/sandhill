//! Positive areas (drawn as `a-start`, `a-line`, `a-saved`; questions 537
//! to 539): the share of each field's tissue above one line per marker,
//! and the vessels, each separate positive piece one vessel, covered when
//! enough of a ring around it is above the coverage marker's line. The
//! lines are set like Positive cells', on pixels: from the no-primary
//! control first, else Otsu's method on the tissue, else by eye (question
//! 537); the area shows as its edge in the marker's colour (question 538).
//! Once measured: the shares, vessels per mm², their sizes and coverage,
//! each sample's values and the tables.

use nsh_core::prelude::*;
use sandhill_proto::{CellThresholdMethod, GuidedStatus, GuidedStepId, ImageRole};

use super::super::Work;
use super::super::area_facts::{self, AreaFacts, AreaLine, AreaTables, PixelExample};
use super::super::{facts, run, words};
use super::positive::{histogram_view, share_above};
use super::{Actions, Mark, Page, WIDE, bar, makes, mark_line, muted, split, tile, toggle};
use crate::look;
use crate::quick::guided::count;
use crate::quick::guided::reads::view::{ok_line, scrolling_table, table_box, table_row, title};
use crate::quick::guided::view::{column, look_at_note, prose, row, t};
use crate::quick::view::{field, gp, line, pill, small_button};
use crate::welcome::widgets::Kind;

pub const AREA_PROSE: &str = "The share of each field’s tissue above one line per marker, and the vessels: each separate positive piece is one vessel. Fields are pooled per sample, as for cells.";

/// The lines' page prose, with the settings in use.
fn line_prose(page: &Page) -> String {
    let s = &page.g.areas.settings;
    format!(
        "One line per marker for the whole experiment, on pixels: tissue brighter than it, after {} µm of smoothing, is positive, and specks under {} µm² are dropped. It never moves field by field.",
        words::number(s.smoothing_um, 1),
        words::number(s.min_positive_um2, 0)
    )
}

fn pct(v: f64) -> String {
    format!("{:.1}%", v * 100.0)
}

fn number(v: f64) -> String {
    if v.abs() >= 100.0 {
        count(v.round() as u64)
    } else {
        words::number(v, 1)
    }
}

/// Image quality has run: the tissue and the lines are found on checked
/// fields.
fn ready(page: &Page) -> bool {
    crate::quick::guided::finished(page.status(GuidedStepId::ImageQuality))
        && page.imaging.quality.is_some()
}

/// The markers measured as areas, from Channels (none before it is saved).
fn markers(page: &Page) -> Vec<sandhill_proto::ImageAreaMarker> {
    area_facts::area_markers(page.analysis).unwrap_or_default()
}

fn label(page: &Page, channel: u32) -> String {
    page.imaging
        .channel_map
        .get(channel as usize)
        .map(|m| m.marker.trim().to_string())
        .filter(|m| !m.is_empty())
        .unwrap_or_else(|| format!("Channel {}", channel + 1))
}

/// A marker's colour from Channels (never the accent).
fn colour_of(page: &Page, channel: u32) -> AdaptiveColor {
    let ix = channel as usize;
    let chosen = page
        .imaging
        .channel_map
        .get(ix)
        .and_then(|m| m.colour.clone());
    let ch = page.imaging.fields.first().and_then(|f| f.channels.get(ix));
    super::data_colour(&super::channel_colour(ch, chosen.as_deref(), ix))
        .unwrap_or_else(|| look::both(0x2bff4f, 0x2bff4f))
}

/// "Measures CD31 and αSMA as areas, and CD31 as vessels covered by αSMA."
pub fn what_sentence(page: &Page) -> String {
    let m = markers(page);
    let areas: Vec<String> = m.iter().map(|c| label(page, c.channel)).collect();
    let areas: Vec<&str> = areas.iter().map(String::as_str).collect();
    let vessels: Vec<String> = m
        .iter()
        .filter(|c| c.vessels)
        .map(|c| match c.coverage {
            Some(cover) => format!(
                "{} as vessels covered by {}",
                label(page, c.channel),
                label(page, cover)
            ),
            None => format!("{} as vessels", label(page, c.channel)),
        })
        .collect();
    let vessels: Vec<&str> = vessels.iter().map(String::as_str).collect();
    let mut s = format!(
        "Measures {} as {}",
        words::and_list(&areas),
        if areas.len() == 1 { "an area" } else { "areas" }
    );
    if !vessels.is_empty() {
        s.push_str(&format!(", and {}", words::and_list(&vessels)));
    }
    s.push_str(", as set in Channels.");
    if !page.g.areas.settings.whole_field {
        s.push_str(
            " The tissue is found first, so a field at the tissue’s edge counts only its tissue.",
        );
    }
    s
}

pub fn areas_body(page: &Page, a: &Actions) -> View {
    let p = gp();
    let g = &page.g.areas;
    let mut body = column()
        .gap(px(look::GAP_8))
        .test_id("positive-areas")
        .child(title("Positive areas"));
    if let Some(error) = &page.g.error {
        body = body.child(line(error.clone(), p.err).max_w(px(WIDE)));
    }
    if !ready(page) {
        return body.child(prose(AREA_PROSE)).child(muted(
            "Run Image quality first: the tissue and the lines are found on checked fields.",
        ));
    }
    if markers(page).is_empty() {
        let open = a.open.clone();
        return body
            .child(prose(AREA_PROSE))
            .child(muted(
                "No marker is measured as an area: Channels’ Measure says what each marker is counted as.",
            ))
            .child(
                small_button("Open Channels", Kind::Plain, true, move || {
                    open(GuidedStepId::Channels)
                })
                .test_id("areas-open-channels"),
            );
    }
    if let Some((Work::Areas, log)) = &page.g.failed {
        body = body.child(mark_line(
            Mark::No,
            "Measuring the areas stopped before the end.",
            true,
        ));
        if !log.is_empty() {
            body = body.child(muted(log.clone()));
        }
    }
    if page.g.running(Work::Areas) {
        return body.child(measuring(page));
    }
    let saved = area_facts::areas(page.analysis);
    if let Some(counting) = super::squares::counting(page, a, &saved) {
        return body.child(counting);
    }
    if measured(page, &saved) && !g.editing {
        return body.child(saved_view(page, a, &saved));
    }
    match &g.lines {
        None if !g.loading => body.child(start(page, a, &saved)),
        None => body
            .child(prose(line_prose(page)))
            .child(mark_line(Mark::Busy, "Reading each marker’s tissue pixels…", false)),
        Some(Err(err)) => {
            let again = a.cells.act(|wb| wb.images_area_lines());
            body.child(prose(line_prose(page)))
                .child(
                    line(format!("The lines couldn’t be read: {err}"), p.err).max_w(px(WIDE)),
                )
                .child(
                    small_button("Try Again", Kind::Plain, true, move || again())
                        .test_id("areas-retry"),
                )
        }
        Some(Ok(lines)) if lines.is_empty() => body.child(muted(
            "No marker is measured as an area: Channels’ Measure says what each marker is counted as.",
        )),
        Some(Ok(lines)) => {
            let shown = g.shown.min(lines.len() - 1);
            body = body
                .child(prose(line_prose(page)))
                .child(controls(page, a, lines, shown));
            if g.loading {
                body = body.child(muted("Reading the pixels again…"));
            }
            body.child(setting(page, a, &lines[shown]))
        }
    }
}

/// Measured with the lines now: done (or a warning), and the tables
/// written.
fn measured(page: &Page, saved: &AreaFacts) -> bool {
    matches!(
        page.status(GuidedStepId::PositiveAreas),
        GuidedStatus::Done | GuidedStatus::Warning
    ) && saved.measured()
}

/// While the job runs: the field it is on and what has been measured.
fn measuring(page: &Page) -> View {
    let progress = page
        .g
        .running
        .as_ref()
        .and_then(|r| run::progress_line(&r.job.output))
        .unwrap_or_else(|| "Starting to measure…".into());
    let mut v = column()
        .gap(px(look::GAP_6))
        .child(prose(AREA_PROSE))
        .child(mark_line(Mark::Busy, progress, false));
    if let Some(b) = page
        .g
        .areas
        .progress
        .as_ref()
        .and_then(|p| blocks_view(page, p))
    {
        v = v.child(b);
    }
    v.child(muted(
        "You can go on meanwhile: Sandhill tells you when every field is measured. Stop keeps the blocks already measured; measuring again goes on from there.",
    ))
}

/// A large field measured in blocks: its blocks so far over the field's
/// outline, the count and the memory used.
fn blocks_view(page: &Page, p: &serde_json::Value) -> Option<View> {
    let total = p["total"].as_u64().filter(|t| *t > 1)?;
    let done = p["completed"].as_u64().unwrap_or(0);
    let field_id = p["field"].as_str().unwrap_or_default();
    let field = page.imaging.fields.iter().find(|f| f.id == field_id)?;
    let (w, h) = (
        f64::from(field.width.max(1)),
        f64::from(field.height.max(1)),
    );
    let side = 150.0;
    let k = side / w.max(h);
    let (pw, ph) = (w * k, h * k);
    let mut shapes = String::new();
    for b in p["blocks"].as_array().into_iter().flatten() {
        let n = |s: &str| b[s].as_f64().unwrap_or(0.0) * k;
        shapes.push_str(&format!(
            r##"<rect x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}" fill="#3d6dff" fill-opacity="0.55" stroke="#3d6dff" stroke-width="0.6"/>"##,
            n("x"),
            n("y"),
            n("width"),
            n("height")
        ));
    }
    let markup = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{pw:.0}" height="{ph:.0}" viewBox="0 0 {pw:.0} {ph:.0}"><rect x="0.5" y="0.5" width="{:.0}" height="{:.0}" fill="none" stroke="#888" stroke-width="1"/>{shapes}</svg>"##,
        pw - 1.0,
        ph - 1.0
    );
    let memory = p["peak_memory_bytes"]
        .as_u64()
        .map(|b| format!(" · at most {:.1} GB of memory", b as f64 / 1e9))
        .unwrap_or_default();
    let resumed = p["resumed"]
        .as_u64()
        .filter(|r| *r > 0)
        .map_or(String::new(), |r| {
            format!(" · {} kept from before", count(r))
        });
    Some(
        row()
            .items_start()
            .child(
                nsh_core::element::svg(nsh_core::element::ImageSrc::svg_markup(&markup))
                    .w(px(pw as f32))
                    .h(px(ph as f32)),
            )
            .child(
                column()
                    .gap(px(look::GAP_4))
                    .child(t(format!(
                        "{}: block {} of {}",
                        words::field_place(page.imaging, field_id),
                        count(done),
                        count(total)
                    )))
                    .child(muted(format!(
                        "Blocks of {} pixels, overlapping by {} µm, so a vessel across a seam is joined{resumed}{memory}.",
                        count(p["block_pixels"].as_u64().unwrap_or(2048)),
                        p["overlap_um"].as_f64().unwrap_or(64.0)
                    ))),
            )
            .test_id("areas-blocks"),
    )
}

/// Before the lines: what is measured, how the tissue is found, and what
/// the step makes.
fn start(page: &Page, a: &Actions, saved: &AreaFacts) -> View {
    let s = &page.g.areas.settings;
    let excluded =
        saved.regions.iter().filter(|r| r.exclude).count() + facts::check(page.analysis).regions();
    let left_out = page
        .imaging
        .fields
        .iter()
        .filter(|f| f.exclusion.is_some())
        .count();
    let mut checks = column().gap(px(look::GAP_6)).max_w(px(440.0));
    // The tissue pass's tiles, once it has run at this revision.
    let tissue = area_facts::tissue(page.analysis).filter(|t| t.fields > 0);
    let finding = page.g.running(Work::Tissue);
    if finding {
        checks = checks.child(mark_line(Mark::Busy, tissue_progress(page), false));
    } else if let Some((Work::Tissue, log)) = &page.g.failed {
        let again = a.cells.act(|wb| wb.images_tissue_maybe(true));
        checks = checks
            .child(mark_line(
                Mark::No,
                "Finding the tissue stopped before the end.",
                true,
            ))
            .child(muted(log.clone()))
            .child(
                row().child(
                    small_button("Try Again", Kind::Plain, true, move || again())
                        .test_id("areas-tissue-again"),
                ),
            );
    }
    if let Some(tf) = &tissue {
        checks = checks.child(
            view()
                .flex_row()
                .flex_wrap()
                .gap(px(look::GAP_8))
                .test_id("areas-tissue")
                .child(tile(
                    area_facts::mm2(tf.tissue_um2),
                    &format!(
                        "tissue in {}",
                        words::n(tf.fields as usize, "field", "fields")
                    ),
                    None,
                ))
                .child(tile(
                    tf.share().map(pct).unwrap_or_else(|| "—".into()),
                    "of the fields’ area",
                    None,
                ))
                .child(tile(area_facts::mm2(tf.excluded_um2), "excluded", None)),
        );
    }
    checks = checks.child(ok_line(if s.whole_field {
        "Tissue: the whole field, less what is excluded.".to_string()
    } else {
        "Tissue: where there are nuclei or any channel is above its background, smoothed by 10 µm. Holes over 1,000 µm², such as tears, are not tissue; a vessel’s lumen is.".to_string()
    }));
    checks = checks.child(ok_line(format!(
        "Taken out: {} and {}, as Image quality and Check the cells recorded.",
        words::n(excluded, "excluded region", "excluded regions"),
        words::n(left_out, "left-out field", "left-out fields")
    )));
    let named = saved.regions.iter().filter(|r| !r.exclude).count();
    if named > 0 {
        checks = checks.child(ok_line(format!(
            "{} named in Image quality: each is measured on its own as well as in the whole field.",
            words::n(named, "region", "regions")
        )));
    }
    if let Some(tf) = &tissue {
        let n = tf.under_half.len();
        if n > 0 {
            checks = checks.child(mark_line(
                Mark::Note,
                if n == 1 {
                    "1 field is under half tissue. It counts by its tissue only, so it weighs less in its sample.".to_string()
                } else {
                    format!("{n} fields are under half tissue. They count by their tissue only, so they weigh less in their sample.")
                },
                true,
            ));
        }
        let show = a.cells.act(|wb| wb.images_show_tissue());
        checks = checks.child(
            row().child(
                small_button(
                    "Show the Tissue on Every Field",
                    Kind::Plain,
                    true,
                    move || show(),
                )
                .test_id("areas-show-tissue"),
            ),
        );
    }
    // A field at the tissue's edge, once the tissue is found.
    let field = tissue
        .as_ref()
        .and_then(|t| t.under_half.first().cloned())
        .or_else(|| {
            page.imaging
                .fields
                .iter()
                .find(|f| f.role == ImageRole::Sample && f.exclusion.is_none())
                .map(|f| f.id.clone())
        });
    let mut row_ = view()
        .flex_row()
        .flex_wrap()
        .items_start()
        .gap(px(look::GAP_12));
    if let Some(field) = field.clone() {
        row_ = row_.child(
            column()
                .gap(px(look::GAP_2))
                .flex_none()
                .child(a.cells.tissue_picture(field.clone(), 280.0))
                .child(
                    row()
                        .gap(px(look::GAP_4))
                        .child(t(words::field_place(page.imaging, &field)))
                        .child(line(
                            if tissue.is_some() {
                                "· the tissue’s edge, dashed"
                            } else if finding {
                                "· finding the tissue"
                            } else {
                                "· the tissue is found when measured"
                            },
                            gp().muted,
                        )),
                ),
        );
    }
    row_ = row_.child(checks);
    let vessels = markers(page).iter().any(|m| m.vessels);
    let plots: Vec<(&str, &str)> = if vessels {
        vec![
            (
                "Positive area by sample",
                "Each sample’s share of tissue above the line, by group.",
            ),
            (
                "Vessel sizes",
                "Every vessel’s area by group, to see whether one group’s vessels are larger.",
            ),
        ]
    } else {
        vec![(
            "Positive area by sample",
            "Each sample’s share of tissue above the line, by group.",
        )]
    };
    let tables: Vec<(&str, &str)> = if vessels {
        vec![
            (
                "Areas per field",
                "Tissue and positive area for every field and region (areas.csv).",
            ),
            (
                "Vessels",
                "One row per vessel: its field, area, width, lumen and coverage (vessels.csv).",
            ),
        ]
    } else {
        vec![(
            "Areas per field",
            "Tissue and positive area for every field and region (areas.csv).",
        )]
    };
    column()
        .gap(px(look::GAP_8))
        .child(prose(AREA_PROSE))
        .child(t(what_sentence(page)).max_w(px(WIDE)))
        .child(row_)
        .child(makes(&[("Plots", &plots), ("Tables", &tables)]))
}

/// "Finding the tissue: field 3 of 15", from the pass's log.
fn tissue_progress(page: &Page) -> String {
    let all = page
        .imaging
        .fields
        .iter()
        .filter(|f| f.role == ImageRole::Sample && f.exclusion.is_none())
        .count();
    let done = page.g.running.as_ref().map_or(0, |r| {
        r.job
            .output
            .lines()
            .filter(|l| l.trim_start().starts_with("Preparing tissue for "))
            .count()
    });
    if done == 0 || all == 0 {
        "Finding the tissue in every field…".into()
    } else {
        format!("Finding the tissue: field {} of {all}…", done.min(all))
    }
}

/// The line in use: set by eye, else the suggestion.
fn value_of(page: &Page, l: &AreaLine) -> Option<(f64, CellThresholdMethod)> {
    page.g.areas.method_of(l)
}

/// Marker pills, Set from, and the group names switch.
fn controls(page: &Page, a: &Actions, lines: &[AreaLine], shown: usize) -> View {
    let p = gp();
    let g = &page.g.areas;
    let mut pills = row().gap(px(look::GAP_4));
    for (i, l) in lines.iter().enumerate() {
        let pick = a.cells.act(move |wb| wb.images_area_show(i));
        pills = pills.child(
            pill(&l.label, i == shown, move || pick()).test_id(&format!("areas-marker-{i}")),
        );
    }
    let l = &lines[shown];
    let by_eye = g.drafts.contains_key(&l.channel);
    let channel = l.channel;
    let reset = a.cells.act(move |wb| wb.images_area_set(channel, None));
    let control = l.method == CellThresholdMethod::Control && l.suggestion.is_some();
    let otsu = l.method == CellThresholdMethod::Otsu && l.suggestion.is_some();
    let reset2 = reset.clone();
    let from = row()
        .gap(px(look::GAP_4))
        .child(t("Set from"))
        .child(
            pill("The control", control && !by_eye, move || {
                if control {
                    reset()
                }
            })
            .test_id("areas-from-control"),
        )
        .child(
            pill("Otsu on the tissue", otsu && !by_eye, move || {
                if otsu {
                    reset2()
                }
            })
            .test_id("areas-from-otsu"),
        )
        .child(pill("By eye", by_eye, || {}).test_id("areas-by-eye"));
    let hidden = g.groups_hidden;
    let flip = a.cells.with(|wb, on: bool| wb.images_area_hidden(on));
    column()
        .gap(px(look::GAP_6))
        .child(
            row()
                .child(t("Marker").w(px(110.0)).flex_none())
                .child(pills)
                .child(view().w(px(16.0)))
                .child(from),
        )
        .child(
            row()
                .child(view().w(px(110.0)).flex_none())
                .child(toggle(
                    hidden,
                    "Group names hidden",
                    "areas-hide-groups",
                    move |on| flip(on),
                ))
                .child(t("Group names hidden"))
                .child(line(
                    "Samples show as letters while a line is set.",
                    p.muted,
                )),
        )
}

/// Positive cells' saved line for the same marker, if any.
fn cells_line(page: &Page, channel: u32) -> Option<f64> {
    facts::positive(page.analysis)
        .thresholds
        .iter()
        .find(|s| s.channel == channel)
        .map(|s| s.value)
}

/// The histogram of tissue pixels, the line's numbers, a field and the
/// edge at the line in six samples.
fn setting(page: &Page, a: &Actions, l: &AreaLine) -> View {
    let p = gp();
    let colour = colour_of(page, l.channel);
    let value = value_of(page, l);
    let channel = l.channel;
    let set = a
        .cells
        .with(move |wb, v: f64| wb.images_area_set(channel, Some(v)));
    let ghost = cells_line(page, l.channel);
    let histogram = l.histogram.as_cells();
    let control = l.control_histogram.as_cells();
    let chart = histogram_view(
        &histogram,
        Some(&control).filter(|h| !h.counts.is_empty()),
        value.map(|v| v.0),
        ghost,
        colour,
        (440.0, 176.0),
        Some(set.clone()),
    );
    let mut numbers = column().gap(px(look::GAP_2)).max_w(px(440.0));
    match value {
        Some((v, method)) => {
            let above = share_above(&histogram, v)
                .map(|s| format!(" · {} of the tissue above", pct(s)))
                .unwrap_or_default();
            let how = match method {
                CellThresholdMethod::Control => format!(
                    "Line {} · 99% of the control’s tissue pixels are below it{above}",
                    number(v)
                ),
                CellThresholdMethod::Otsu => {
                    format!("Line {} · Otsu’s method on the tissue{above}", number(v))
                }
                CellThresholdMethod::Manual => match l.suggestion {
                    Some(s) => format!(
                        "Line {}, by eye · moved from the suggested {}{above}",
                        number(v),
                        number(s)
                    ),
                    None => format!("Line {}, by eye{above}", number(v)),
                },
            };
            numbers = numbers.child(t(how).test_id("areas-line"));
        }
        None => {
            numbers = numbers.child(mark_line(
                Mark::Warn,
                "No suggestion: set the line by eye on the histogram.",
                true,
            ));
        }
    }
    if let Some(g) = ghost {
        numbers = numbers.child(muted(format!(
            "Dotted: Positive cells’ line, {}. A cell’s brightness is the average over the cell; a pixel’s is its own, so the area keeps a line of its own.",
            number(g)
        )));
    }
    if l.weak && l.method == CellThresholdMethod::Otsu {
        numbers = numbers.child(mark_line(
            Mark::Warn,
            format!(
                "No clear dim and bright pixels: {} is a weak suggestion. Set the line by eye, with the examples.",
                l.suggestion.map(number).unwrap_or_default()
            ),
            true,
        ));
    }
    if l.weak && l.method == CellThresholdMethod::Control {
        numbers = numbers.child(mark_line(
            Mark::Warn,
            format!(
                "The control has {} sampled tissue pixels, under the 200 a line needs.",
                count(l.control_pixels)
            ),
            true,
        ));
    }
    let left = column().gap(px(look::GAP_6)).child(chart).child(numbers);
    // A field near the line.
    let example = l.examples.iter().find(|e| e.above).or(l.examples.first());
    let field_id = example
        .map(|e| e.field.clone())
        .or_else(|| {
            page.imaging
                .fields
                .iter()
                .find(|f| f.role == ImageRole::Sample && f.exclusion.is_none())
                .map(|f| f.id.clone())
        })
        .unwrap_or_default();
    let where_ = example
        .map(|e| format!("Sample {}", e.sample))
        .unwrap_or_else(|| words::field_place(page.imaging, &field_id));
    let right = column()
        .gap(px(look::GAP_2))
        .child(
            a.cells
                .area_picture(field_id, 250.0, None, l.channel, value.map(|v| v.0)),
        )
        .child(t(where_));
    // Typed by hand.
    let typed = signal(String::new());
    let typed_row = row()
        .child(line(
            "Click the histogram to move the line, or type it:",
            p.muted,
        ))
        .child(field(typed, "Value").w(px(80.0)).test_id("areas-type"))
        .child(
            small_button("Set", Kind::Plain, true, move || {
                if let Ok(v) = typed.get_untracked().trim().replace(',', "").parse::<f64>() {
                    set(v)
                }
            })
            .test_id("areas-type-set"),
        );
    let mut v = column()
        .gap(px(look::GAP_8))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_start()
                .gap(px(look::GAP_12))
                .child(left)
                .child(right),
        )
        .child(typed_row);
    let examples: Vec<&PixelExample> = l.examples.iter().filter(|e| e.above).take(6).collect();
    if !examples.is_empty() {
        v = v.child(edge_row(page, a, l, &examples, value.map(|v| v.0)));
    }
    v
}

/// The edge at the line in a field of each of six samples (question 538).
fn edge_row(
    page: &Page,
    a: &Actions,
    l: &AreaLine,
    examples: &[&PixelExample],
    value: Option<f64>,
) -> View {
    let p = gp();
    let mut strip = view().flex_row().gap(px(look::GAP_6));
    for e in examples {
        let crop = [
            (e.x - 64.0).max(0.0) as u32,
            (e.y - 64.0).max(0.0) as u32,
            128,
            128,
        ];
        strip = strip.child(
            column()
                .gap(px(1.0))
                .items_center()
                .child(
                    a.cells
                        .area_picture(e.field.clone(), 92.0, Some(crop), l.channel, value),
                )
                .child(line(format!("Sample {}", e.sample), p.muted)),
        );
    }
    let n = examples.len();
    let _ = page;
    column()
        .gap(px(look::GAP_4))
        .child(
            t(format!(
                "The edge at the line, a field of {}",
                words::n(n, "sample", "samples")
            ))
            .font_weight(FontWeight::MEDIUM),
        )
        .child(strip)
}

// ---- Saved -----------------------------------------------------------------------

/// The measured results beside their notes.
fn saved_view(page: &Page, a: &Actions, saved: &AreaFacts) -> View {
    let p = gp();
    let tables = match &page.g.areas.tables {
        Some((_, Ok(t))) => Some(t),
        _ => None,
    };
    let m = markers(page);
    let mut results = column().gap(px(look::GAP_8));
    let mut tiles = view().flex_row().flex_wrap().gap(px(look::GAP_8));
    if let Some(tb) = tables {
        for c in &m {
            tiles = tiles.child(tile(
                tb.all
                    .share(c.channel)
                    .map(pct)
                    .unwrap_or_else(|| "—".into()),
                &format!("{}+ area", label(page, c.channel)),
                None,
            ));
        }
        let vessel_markers: Vec<_> = m.iter().filter(|c| c.vessels).collect();
        let one = vessel_markers.len() == 1;
        for c in &vessel_markers {
            let name = label(page, c.channel);
            let named = |s: &str| {
                if one {
                    s.to_string()
                } else {
                    format!("{name} {s}")
                }
            };
            let sum = tb.vessels_of(c.channel, None);
            tiles = tiles.child(tile(
                tb.density(c.channel, None)
                    .map(|d| count(d.round() as u64))
                    .unwrap_or_else(|| "—".into()),
                &named("vessels per mm²"),
                None,
            ));
            tiles = tiles.child(tile(
                sum.median_um2
                    .map(|v| format!("{} µm²", number(v)))
                    .unwrap_or_else(|| "—".into()),
                &named("median vessel"),
                None,
            ));
            if c.coverage.is_some() {
                tiles = tiles.child(tile(
                    sum.covered_share()
                        .map(|s| format!("{:.0}%", s * 100.0))
                        .unwrap_or_else(|| "—".into()),
                    &named("vessels covered"),
                    None,
                ));
            }
        }
    } else {
        tiles = tiles.child(muted("Reading the tables…"));
    }
    results = results.child(tiles).child(
        t(saved_sentence(page, saved, tables))
            .max_w(px(WIDE))
            .test_id("areas-saved"),
    );
    if let Some(tb) = tables {
        results = results.child(figures(page, tb));
        if let Some(table) = sample_table(page, tb) {
            results = results.child(table);
        }
    }
    if let Some(table) = saved.areas_table.clone() {
        let open = a.cells.act(move |wb| wb.open_file(table.clone()));
        results = results.child(crate::quick::guided::view::result_table(
            "Areas per field",
            small_button("Open Table", Kind::Plain, true, move || open())
                .test_id("areas-open-fields"),
        ));
    }
    if let Some(table) = saved
        .vessels_table
        .clone()
        .filter(|_| m.iter().any(|c| c.vessels))
    {
        let open = a.cells.act(move |wb| wb.open_file(table.clone()));
        results = results.child(crate::quick::guided::view::result_table(
            "Vessels, one row each",
            small_button("Open Table", Kind::Plain, true, move || open())
                .test_id("areas-open-vessels"),
        ));
    }
    let mut notes = column().gap(px(look::GAP_6)).child(ok_line(
        "One line per marker on pixels, for the whole experiment; no field has its own.",
    ));
    for (c, _) in saved.thresholds.iter().map(|t| (t.channel, ())) {
        let vessels = area_facts::area_markers(page.analysis)
            .unwrap_or_default()
            .iter()
            .any(|m| m.channel == c && m.vessels);
        if vessels {
            let left = saved.edge_left_out(c, None);
            notes = notes.child(ok_line(format!(
                "Counting frame: a vessel touching a field’s top or left edge counts, one touching its bottom or right doesn’t, so a vessel across two fields counts once. {} left out; sizes use whole vessels only.",
                words::n(left as usize, "vessel", "vessels")
            )));
        }
    }
    for line_ in &saved.histograms {
        if line_.method == CellThresholdMethod::Control && !line_.weak {
            notes = notes.child(ok_line(format!(
                "{}’s control has {} sampled tissue pixels, over the 200 a line needs.",
                line_.label,
                count(line_.control_pixels)
            )));
        }
    }
    if let Some(step) = facts::step_of(page.analysis, GuidedStepId::PositiveAreas) {
        for check in &step.checks {
            notes = notes.child(mark_line(Mark::Warn, check.text.clone(), true));
        }
    }
    // What a vessel profile is: a note, not a warning.
    if let Some(caution) = &saved.vessel_caution {
        notes = notes.child(mark_line(Mark::Note, caution.clone(), true));
    }
    notes = notes.child(look_at_note(
        "Whether the edge follows the vessel walls in a field of each group, not the background between them. The image view shows it on every field.",
    ));
    let _ = p;
    let qupath = a.cells.act(|wb| wb.images_qupath_out(true));
    notes = notes.child(
        row().child(
            small_button(
                "Save for QuPath…",
                Kind::Plain,
                !page.sending(),
                move || qupath(),
            )
            .test_id("areas-save-qupath"),
        ),
    );
    results = results.children(super::squares::squares_section(page, a, saved));
    column()
        .gap(px(look::GAP_8))
        .child(split(results, notes))
        .children(super::qupath::export_card(page, a))
}

/// "CD31: 540 and αSMA: 300, each from the no-primary control's tissue
/// pixels (99% below), set with the group names hidden. …"
fn saved_sentence(page: &Page, saved: &AreaFacts, tables: Option<&AreaTables>) -> String {
    let lines: Vec<String> = saved
        .thresholds
        .iter()
        .map(|s| format!("{}: {}", s.marker, number(s.value)))
        .collect();
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    let all_control = !saved.thresholds.is_empty()
        && saved
            .thresholds
            .iter()
            .all(|s| s.method == CellThresholdMethod::Control);
    let how = if all_control {
        if saved.thresholds.len() == 1 {
            ", from the no-primary control’s tissue pixels (99% below)"
        } else {
            ", each from the no-primary control’s tissue pixels (99% below)"
        }
    } else {
        ""
    };
    let hidden = if saved.groups_hidden {
        ", set with the group names hidden"
    } else {
        ""
    };
    let mut s = format!("{}{how}{hidden}.", words::and_list(&lines));
    if let Some(tb) = tables {
        let vessels = tb.vessels.len();
        let tissue = tb.all.tissue_um2 / 1e6;
        if markers(page).iter().any(|m| m.vessels) {
            s.push_str(&format!(
                " {} in {} mm² of tissue",
                words::n(vessels, "vessel", "vessels"),
                words::number(tissue, 2)
            ));
            if let Some(cover) = markers(page).iter().find_map(|m| m.coverage) {
                let st = saved.settings.clone().unwrap_or_default();
                s.push_str(&format!(
                    "; a vessel is covered when {} is above its line on at least {}% of a ring {} µm out from its edge.",
                    label(page, cover),
                    words::number(st.covered_fraction * 100.0, 0),
                    words::number(st.ring_um, 1)
                ));
            } else {
                s.push('.');
            }
        } else {
            s.push_str(&format!(
                " {} mm² of tissue measured.",
                words::number(tissue, 2)
            ));
        }
    }
    s
}

/// Each sample's group (its group factor's value), when names are shown.
fn group_of(page: &Page, sample: &str) -> Option<String> {
    let s = &page.imaging.samples;
    let factor = s.group_factor.as_deref()?;
    s.rows
        .iter()
        .find(|r| r.sample == sample)?
        .factors
        .get(factor)
        .cloned()
}

/// A figure's width on the saved page (the drawing's largest).
const FIG_W: f32 = 280.0;

/// Vessel sizes by group, and each sample's area share by group.
fn figures(page: &Page, tb: &AreaTables) -> View {
    let p = gp();
    // Side by side as drawn: two figures 280 wide fit the results column.
    let mut figs = view().flex_row().flex_wrap().gap(px(look::GAP_6));
    // Vessel sizes, a histogram of log area per group.
    let vessel = markers(page).into_iter().find(|m| m.vessels);
    if let Some(v) = &vessel {
        let areas: Vec<(String, f64)> = tb
            .vessels
            .iter()
            .filter(|x| x.channel == v.channel)
            .filter_map(|x| {
                Some((
                    group_of(page, &x.sample).unwrap_or_default(),
                    x.area_um2.filter(|a| *a > 0.0)?,
                ))
            })
            .collect();
        if !areas.is_empty() {
            let mut fig = column().items_center().gap(px(look::GAP_2));
            let mut groups: Vec<String> = areas.iter().map(|(g, _)| g.clone()).collect();
            groups.sort();
            groups.dedup();
            let lo = areas
                .iter()
                .map(|(_, a)| a.ln_1p())
                .fold(f64::MAX, f64::min);
            let hi = areas
                .iter()
                .map(|(_, a)| a.ln_1p())
                .fold(f64::MIN, f64::max);
            for g in &groups {
                let h = log_histogram(
                    areas.iter().filter(|(x, _)| x == g).map(|(_, a)| *a),
                    lo,
                    hi.max(lo + 1e-6),
                );
                if groups.len() > 1 {
                    fig = fig.child(line(g.clone(), p.muted).w_full());
                }
                fig = fig.child(histogram_view(
                    &h,
                    None,
                    None,
                    None,
                    colour_of(page, v.channel),
                    (FIG_W, if groups.len() > 1 { 70.0 } else { 120.0 }),
                    None,
                ));
            }
            figs = figs.child(fig.child(t("Vessel sizes by group (µm², log scale)")));
        }
    }
    // Each sample's share or density, a dot per sample by group.
    let (title_, values): (String, Vec<(String, f64)>) = match &vessel {
        Some(v) => (
            "Vessels per mm² of tissue, a dot per sample".into(),
            tb.by_sample
                .iter()
                .filter_map(|(s, _)| Some((s.clone(), tb.density(v.channel, Some(s))?)))
                .collect(),
        ),
        None => match markers(page).first() {
            Some(m) => (
                format!("{}+ area, a dot per sample", label(page, m.channel)),
                tb.by_sample
                    .iter()
                    .filter_map(|(s, a)| Some((s.clone(), a.share(m.channel)? * 100.0)))
                    .collect(),
            ),
            None => (String::new(), Vec::new()),
        },
    };
    if !values.is_empty() {
        figs = figs.child(
            column()
                .items_center()
                .gap(px(look::GAP_2))
                .child(dots(page, &values, (FIG_W, 140.0)))
                .child(t(title_)),
        );
    }
    figs
}

/// A histogram of positive values in signed log units, as the
/// histograms elsewhere draw them.
fn log_histogram(values: impl Iterator<Item = f64>, lo: f64, hi: f64) -> facts::Histogram {
    const BINS: usize = 32;
    let mut counts = vec![0u64; BINS];
    let mut n = 0;
    for v in values {
        let u = v.ln_1p();
        let i = (((u - lo) / (hi - lo)) * BINS as f64).floor() as isize;
        counts[i.clamp(0, BINS as isize - 1) as usize] += 1;
        n += 1;
    }
    facts::Histogram {
        edges: (0..=BINS)
            .map(|i| lo + (hi - lo) * i as f64 / BINS as f64)
            .collect(),
        counts,
        positive: 0,
        cells: n,
    }
}

/// One dot per sample, in a column per group, with each group's median.
fn dots(page: &Page, values: &[(String, f64)], (w, h): (f32, f32)) -> View {
    let p = gp();
    let mut groups: Vec<String> = values
        .iter()
        .map(|(s, _)| group_of(page, s).unwrap_or_default())
        .collect();
    groups.sort();
    groups.dedup();
    let top = values.iter().map(|(_, v)| *v).fold(0.0, f64::max).max(1e-9) * 1.1;
    let col_w = w / groups.len().max(1) as f32;
    let mut plot = view()
        .relative()
        .w(px(w))
        .h(px(h))
        .border_b_1()
        .border_l_1()
        .border_color(p.line);
    for (gi, g) in groups.iter().enumerate() {
        let mut vs: Vec<f64> = values
            .iter()
            .filter(|(s, _)| group_of(page, s).unwrap_or_default() == *g)
            .map(|(_, v)| *v)
            .collect();
        for (i, v) in vs.iter().enumerate() {
            let x = col_w * (gi as f32 + 0.5) + ((i % 5) as f32 - 2.0) * 6.0;
            let y = h - (v / top) as f32 * h;
            plot = plot.child(
                view()
                    .absolute()
                    .left(px(x - 4.0))
                    .top(px(y - 4.0))
                    .size(px(8.0))
                    .rounded_full()
                    .bg(p.muted),
            );
        }
        if let Some(m) = area_facts::median(&mut vs) {
            let y = h - (m / top) as f32 * h;
            plot = plot.child(
                view()
                    .absolute()
                    .left(px(col_w * (gi as f32 + 0.5) - 18.0))
                    .top(px(y))
                    .w(px(36.0))
                    .h(px(2.0))
                    .bg(p.text),
            );
        }
        plot = plot.child(
            view()
                .absolute()
                .left(px(col_w * gi as f32))
                .top(px(h + 2.0))
                .w(px(col_w))
                .items_center()
                .child(line(
                    if g.is_empty() {
                        "All".to_string()
                    } else {
                        g.clone()
                    },
                    p.muted,
                )),
        );
    }
    view().pb(px(look::row())).child(plot)
}

/// Each sample's area share per marker, then vessels per mm² and the
/// share covered.
fn sample_table(page: &Page, tb: &AreaTables) -> Option<View> {
    if tb.by_sample.is_empty() {
        return None;
    }
    // Each column is as wide as its longest text, as drawn, so the
    // table fits beside the notes instead of being cut off.
    let fit = |texts: &[&str], least: f32| {
        let longest = texts.iter().map(|s| s.chars().count()).max().unwrap_or(0);
        (longest as f32 * look::body() * 0.56 + 2.0 * look::GAP_8).max(least)
    };
    let m = markers(page);
    let head = |s: String| t(s).font_weight(FontWeight::SEMIBOLD);
    let samples: Vec<&str> = tb.by_sample.iter().map(|(s, _)| s.as_str()).collect();
    let sample = fit(&[&samples[..], &["Sample"]].concat(), 72.0);
    let mut names = Vec::new();
    for c in &m {
        names.push(format!("{}+ area", label(page, c.channel)));
    }
    for c in m.iter().filter(|c| c.vessels) {
        names.push("Vessels per mm²".to_string());
        if c.coverage.is_some() {
            names.push("Covered".to_string());
        }
    }
    let widths: Vec<f32> = names
        .iter()
        .map(|n| fit(&[n.as_str(), "100.0%"], 72.0))
        .collect();
    let width = sample + widths.iter().sum::<f32>();
    let mut header = table_row(true, false).child(super::cell(Some(sample), head("Sample".into())));
    for (n, w) in names.into_iter().zip(&widths) {
        header = header.child(super::number_cell(*w, n));
    }
    let mut b = table_box().child(header);
    for (i, (name, sum)) in tb.by_sample.iter().enumerate() {
        let mut r = table_row(false, i % 2 == 1)
            .child(super::cell(Some(sample), super::cell_text(name.clone())));
        let mut w = widths.iter().copied();
        for c in &m {
            r = r.child(super::number_cell(
                w.next().unwrap_or(72.0),
                sum.share(c.channel).map(pct).unwrap_or_else(|| "—".into()),
            ));
        }
        for c in m.iter().filter(|c| c.vessels) {
            r = r.child(super::number_cell(
                w.next().unwrap_or(72.0),
                tb.density(c.channel, Some(name))
                    .map(|d| count(d.round() as u64))
                    .unwrap_or_else(|| "—".into()),
            ));
            if c.coverage.is_some() {
                r = r.child(super::number_cell(
                    w.next().unwrap_or(72.0),
                    tb.vessels_of(c.channel, Some(name))
                        .covered_share()
                        .map(|s| format!("{:.0}%", s * 100.0))
                        .unwrap_or_else(|| "—".into()),
                ));
            }
        }
        b = b.child(r);
    }
    Some(scrolling_table(b, width))
}

// ---- Footer and rail -------------------------------------------------------------

pub fn areas_footer(page: &Page, a: &Actions) -> View {
    let g = &page.g.areas;
    let busy = page.sending() || page.g.running.is_some();
    if page.g.running(Work::Tissue)
        && let Some(v) = super::running_footer(page, a, tissue_progress(page), "finding the tissue")
    {
        return v;
    }
    if page.g.running(Work::Areas) {
        let message = page
            .g
            .running
            .as_ref()
            .and_then(|r| run::progress_line(&r.job.output))
            .unwrap_or_else(|| "Measuring areas and vessels".into());
        if let Some(v) = super::running_footer(page, a, message, "measuring") {
            return v;
        }
    }
    if let Some(counting) = super::squares::counting_footer(page) {
        return counting;
    }
    if !ready(page) {
        return bar(
            Mark::Warn,
            "Run Image quality first.".into(),
            vec![small_button("Continue", Kind::Primary, false, || {}).test_id("guided-continue")],
        );
    }
    let open = a.open.clone();
    if markers(page).is_empty() {
        return bar(
            Mark::Note,
            "No marker is measured as an area.".into(),
            vec![
                small_button("Continue", Kind::Primary, !busy, move || {
                    open(GuidedStepId::CompareGroups)
                })
                .test_id("guided-continue"),
            ],
        );
    }
    let saved = area_facts::areas(page.analysis);
    if measured(page, &saved) && !g.editing {
        let change = a.cells.act(|wb| wb.images_area_edit(true));
        let n = saved.thresholds.len();
        let vessels = match &g.tables {
            Some((_, Ok(t))) if markers(page).iter().any(|m| m.vessels) => {
                format!(
                    "; {} measured",
                    words::n(t.vessels.len(), "vessel", "vessels")
                )
            }
            _ => String::new(),
        };
        let lines = if n == 1 {
            "The line is saved".to_string()
        } else if n == 2 {
            "Both lines saved".to_string()
        } else {
            format!("All {n} lines saved")
        };
        return bar(
            Mark::Ok,
            format!("{lines}{vessels}"),
            vec![
                small_button("Change…", Kind::Plain, !busy, move || change())
                    .test_id("areas-change"),
                small_button("Continue", Kind::Primary, !busy, move || {
                    open(GuidedStepId::CompareGroups)
                })
                .test_id("guided-continue"),
            ],
        );
    }
    let lines: &[AreaLine] = match &g.lines {
        Some(Ok(l)) if !l.is_empty() => l,
        None if !g.loading => {
            let start = a.cells.act(|wb| wb.images_area_lines());
            return super::plain_bar(
                "One line per marker comes next.".into(),
                vec![
                    small_button("Set the Lines", Kind::Primary, !busy, move || start())
                        .test_id("areas-set-lines"),
                ],
            );
        }
        _ => {
            return bar(
                Mark::Busy,
                "Reading each marker’s tissue pixels".into(),
                vec![
                    small_button("Save the Lines", Kind::Primary, false, || {})
                        .test_id("areas-save"),
                ],
            );
        }
    };
    let shown = g.shown.min(lines.len() - 1);
    let l = &lines[shown];
    let missing: Vec<&str> = lines
        .iter()
        .filter(|l| {
            !g.drafts.contains_key(&l.channel)
                && (l.suggestion.is_none() || l.weak && l.method == CellThresholdMethod::Otsu)
        })
        .map(|l| l.label.as_str())
        .collect();
    let message = match value_of(page, l) {
        Some((v, m)) if !missing.contains(&l.label.as_str()) => {
            let next = lines
                .get(shown + 1)
                .map(|n| format!(" {} is next.", n.label))
                .unwrap_or_default();
            let how = match m {
                CellThresholdMethod::Control => "from the control",
                CellThresholdMethod::Otsu => "from the tissue",
                CellThresholdMethod::Manual => "set by eye",
            };
            format!("{}: {}, {how}.{next}", l.label, number(v))
        }
        _ => format!(
            "Set {}’s line: click the histogram or type a value.",
            l.label
        ),
    };
    let mut buttons = Vec::new();
    if g.editing {
        let back = a.cells.act(|wb| wb.images_area_edit(false));
        buttons.push(
            small_button("Cancel", Kind::Plain, true, move || back()).test_id("areas-cancel"),
        );
    }
    if shown + 1 < lines.len() {
        let next = a.cells.act(move |wb| wb.images_area_show(shown + 1));
        buttons.push(
            small_button("Next Marker", Kind::Plain, true, move || next()).test_id("areas-next"),
        );
    }
    let save = a.cells.act(|wb| wb.images_area_measure());
    buttons.push(
        small_button(
            if lines.len() == 1 {
                "Save the Line"
            } else {
                "Save the Lines"
            },
            Kind::Primary,
            !busy && missing.is_empty() && !g.loading,
            move || save(),
        )
        .test_id("areas-save"),
    );
    super::plain_bar(message, buttons)
}

/// The rail's line for Positive areas: "CD31 5.5% and αSMA 3.0% of
/// tissue · 213 vessels per mm²".
pub fn areas_rail(page: &Page) -> Option<String> {
    let saved = area_facts::areas(page.analysis);
    if !saved.measured() {
        return None;
    }
    let tb = match &page.g.areas.tables {
        Some((_, Ok(t))) => t,
        _ => {
            let names: Vec<&str> = saved.thresholds.iter().map(|s| s.marker.as_str()).collect();
            return Some(format!(
                "{} {}",
                words::and_list(&names),
                if names.len() == 1 { "line" } else { "lines" }
            ));
        }
    };
    let m = markers(page);
    let shares: Vec<String> = m
        .iter()
        .filter_map(|c| {
            Some(format!(
                "{} {}",
                label(page, c.channel),
                pct(tb.all.share(c.channel)?)
            ))
        })
        .collect();
    let shares: Vec<&str> = shares.iter().map(String::as_str).collect();
    let mut s = format!("{} of tissue", words::and_list(&shares));
    if let Some(v) = m.iter().find(|c| c.vessels)
        && let Some(d) = tb.density(v.channel, None)
    {
        s.push_str(&format!(" · {} vessels per mm²", count(d.round() as u64)));
    }
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vessel_areas_bin_on_the_log_scale() {
        let h = log_histogram(
            [10.0, 100.0, 1000.0].into_iter(),
            10f64.ln_1p(),
            1000f64.ln_1p(),
        );
        assert_eq!(h.cells, 3);
        assert_eq!(h.counts.iter().sum::<u64>(), 3);
        assert_eq!(h.counts[0], 1);
        assert_eq!(*h.counts.last().unwrap(), 1);
    }
}
