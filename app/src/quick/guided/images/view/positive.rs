//! Positive cells (drawn as `p-control`, `p-eye`, `p-otsu`, `p-saved`,
//! `p-double`; questions 512 and 513): one line per marker for the whole
//! experiment, from the no-primary control, else from all cells (Otsu's
//! method), else by eye; the histogram with the line, a field whose
//! outlines follow it, and cells just below and above it. Group names
//! are hidden while lines are set. Once saved: the shares, the lines by
//! group, the two markers against each other and the double-positive
//! share out of the first marker's positive cells.

use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_proto::{
    CellThreshold, CellThresholdMethod, DoublePositiveDenominator, GuidedStepId, ImageRole,
};

use super::super::cells::LineDraft;
use super::super::facts::{self, Example, Histogram, MarkerLine, PositiveFacts};
use super::super::words;
use super::{Actions, Mark, Page, WIDE, bar, mark_line, muted, split, tile, toggle};
use crate::images::outlines::OutlineSpec;
use crate::look;
use crate::quick::guided::count;
use crate::quick::guided::reads::view::{
    numeric_cell, ok_line, scrolling_table, table_box, table_row, title,
};
use crate::quick::guided::view::{bold, column, look_at_note, prose, row, t};
use crate::quick::view::{field, gp, line, pill, small_button};
use crate::welcome::widgets::Kind;

pub const POS_PROSE: &str = "One line per marker for the whole experiment: a cell brighter than it is positive. It never moves field by field, so a dim field stays dim.";

/// Signed log units, as the daemon's histograms use.
pub fn slog(v: f64) -> f64 {
    v.signum() * v.abs().ln_1p()
}

/// Back from signed log units.
pub fn unslog(u: f64) -> f64 {
    u.signum() * u.abs().exp_m1()
}

/// The line in use for `line`: the one set by eye, else the suggestion.
fn value_of(page: &Page, line: &MarkerLine) -> Option<(f64, CellThresholdMethod)> {
    match page.g.cells.drafts.get(&line.channel) {
        Some(d) => Some((d.value, d.method)),
        None => line.suggestion.map(|v| (v, line.method)),
    }
}

/// The share of cells above `value`, from the histogram (a bin split by
/// the line counts in proportion).
pub fn share_above(h: &Histogram, value: f64) -> Option<f64> {
    let total: u64 = h.counts.iter().sum();
    if total == 0 || h.edges.len() != h.counts.len() + 1 {
        return None;
    }
    let at = slog(value);
    let mut above = 0.0;
    for (i, n) in h.counts.iter().enumerate() {
        let (lo, hi) = (h.edges[i], h.edges[i + 1]);
        if lo >= at {
            above += *n as f64;
        } else if hi > at && hi > lo {
            above += *n as f64 * (hi - at) / (hi - lo);
        }
    }
    Some(above / total as f64)
}

fn pct(v: f64) -> String {
    format!("{:.1}%", v * 100.0)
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

/// "412, from the control" and how it was set.
fn source_words(method: CellThresholdMethod) -> &'static str {
    match method {
        CellThresholdMethod::Control => "from the control",
        CellThresholdMethod::Otsu => "from all cells",
        CellThresholdMethod::Manual => "set by eye",
    }
}

fn number(v: f64) -> String {
    if v.abs() >= 100.0 {
        count(v.round() as u64)
    } else {
        words::number(v, 1)
    }
}

pub fn positive_body(page: &Page, a: &Actions) -> View {
    if super::skipped_step(page, GuidedStepId::PositiveCells) {
        return super::skipped_body(GuidedStepId::PositiveCells);
    }
    let p = gp();
    let c = &page.g.cells;
    let mut body = column()
        .gap(px(look::GAP_8))
        .test_id("positive-cells")
        .child(title("Positive cells"));
    if let Some(error) = &page.g.error {
        body = body.child(line(error.clone(), p.err).max_w(px(WIDE)));
    }
    if !crate::quick::guided::finished(page.status(GuidedStepId::CheckCells)) {
        return body.child(prose(POS_PROSE)).child(muted(
            "Check the cells first: the lines are set on checked outlines.",
        ));
    }
    let saved = facts::positive(page.analysis);
    let done = crate::quick::guided::finished(page.status(GuidedStepId::PositiveCells))
        && !saved.thresholds.is_empty();
    if done && !c.editing_lines {
        return body.child(saved_view(page, a, &saved));
    }
    body = body.child(prose(POS_PROSE));
    match &c.lines {
        None => body.child(muted("Reading each marker’s cells…")),
        Some(Err(err)) => {
            let again = a.cells.act(|wb| wb.images_lines());
            body.child(line(format!("The lines couldn’t be read: {err}"), p.err).max_w(px(WIDE)))
                .child(
                    small_button("Try Again", Kind::Plain, true, move || again())
                        .test_id("positive-retry"),
                )
        }
        Some(Ok(lines)) if lines.is_empty() => {
            let open = a.open.clone();
            body.child(muted(
                "No marker is measured: Channels’ Measure says what each marker is counted as. Cell counts and shapes go on without lines.",
            ))
            .child(
                small_button("Open Channels", Kind::Plain, true, move || {
                    open(GuidedStepId::Channels)
                })
                .test_id("positive-open-channels"),
            )
        }
        Some(Ok(lines)) => {
            let shown = c.shown.min(lines.len() - 1);
            let line_ = &lines[shown];
            body = body.child(controls(page, a, lines, shown));
            if c.loading_lines {
                body = body.child(muted("Reading the cells again…"));
            }
            body.child(setting(page, a, line_))
        }
    }
}

/// Marker pills, Set from, and the group names switch.
fn controls(page: &Page, a: &Actions, lines: &[MarkerLine], shown: usize) -> View {
    let p = gp();
    let c = &page.g.cells;
    let mut markers = row().gap(px(look::GAP_4));
    for (i, l) in lines.iter().enumerate() {
        let pick = a.cells.act(move |wb| wb.images_show_line(i));
        markers = markers.child(
            pill(&l.label, i == shown, move || pick()).test_id(&format!("positive-marker-{i}")),
        );
    }
    let l = &lines[shown];
    let by_eye = c.drafts.contains_key(&l.channel);
    let channel = l.channel;
    let reset = a.cells.act(move |wb| wb.images_set_line(channel, None));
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
            .test_id("positive-from-control"),
        )
        .child(
            pill("All cells", otsu && !by_eye, move || {
                if otsu {
                    reset2()
                }
            })
            .test_id("positive-from-all"),
        )
        .child(pill("By eye", by_eye, || {}).test_id("positive-by-eye"));
    let hidden = c.groups_hidden;
    let flip = a.cells.with(|wb, on: bool| wb.images_groups_hidden(on));
    column()
        .gap(px(look::GAP_6))
        .child(
            row()
                .child(t("Marker").w(px(110.0)).flex_none())
                .child(markers)
                .child(view().w(px(16.0)))
                .child(from),
        )
        .child(
            row()
                .child(view().w(px(110.0)).flex_none())
                .child(toggle(hidden, "Group names hidden", "positive-hide-groups", move |on| {
                    flip(on)
                }))
                .child(t("Group names hidden"))
                .child(line(
                    "Samples show as letters while a line is set, so it can’t lean towards the expected answer.",
                    p.muted,
                )),
        )
}

/// The histogram, the line's numbers, a field following it, examples.
fn setting(page: &Page, a: &Actions, l: &MarkerLine) -> View {
    let p = gp();
    let colour = colour_of(page, l.channel);
    let value = value_of(page, l);
    let channel = l.channel;
    let set = a.cells.with(move |wb, v: f64| {
        wb.images_set_line(
            channel,
            Some(LineDraft {
                value: v,
                method: CellThresholdMethod::Manual,
            }),
        )
    });
    let ghost = page
        .g
        .cells
        .drafts
        .contains_key(&l.channel)
        .then_some(l.suggestion)
        .flatten();
    let chart = histogram_view(
        &l.histogram,
        Some(&l.control_histogram).filter(|h| !h.counts.is_empty()),
        value.map(|v| v.0),
        ghost,
        colour,
        (440.0, 176.0),
        Some(set.clone()),
    );
    let mut numbers = column().gap(px(look::GAP_2));
    match value {
        Some((v, method)) => {
            let above = share_above(&l.histogram, v)
                .map(|s| format!(" · {} of all cells above", pct(s)))
                .unwrap_or_default();
            let how = match method {
                CellThresholdMethod::Control => format!(
                    "Line {} · 99% of the control’s {} cells are below it{above}",
                    number(v),
                    count(l.control_cells)
                ),
                CellThresholdMethod::Otsu => {
                    format!("Line {} · from all cells (Otsu’s method){above}", number(v))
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
            numbers = numbers.child(t(how).test_id("positive-line"));
            numbers = numbers.child(muted(match method {
                CellThresholdMethod::Control => {
                    "From the no-primary control fields: about 1 cell in 100 is called positive by mistake."
                }
                CellThresholdMethod::Otsu => {
                    "Without a control the line comes from all cells together: Otsu’s method on the logarithm of brightness."
                }
                CellThresholdMethod::Manual => {
                    "Set by eye is recorded as such, with the suggestion beside it; the report says so."
                }
            }));
        }
        None => {
            numbers = numbers.child(mark_line(
                Mark::Warn,
                "No suggestion: set the line by eye on the histogram.",
                true,
            ));
        }
    }
    if l.weak && l.method == CellThresholdMethod::Otsu {
        numbers = numbers.child(mark_line(
            Mark::Warn,
            format!(
                "No clear dim and bright groups: {} is a weak suggestion. Set the line by eye, with the examples.",
                l.suggestion.map(number).unwrap_or_default()
            ),
            true,
        ));
    }
    if l.weak && l.method == CellThresholdMethod::Control {
        numbers = numbers.child(mark_line(
            Mark::Warn,
            format!(
                "The control has {} cells, under the 200 a line needs.",
                count(l.control_cells)
            ),
            true,
        ));
    }
    // Typed by hand.
    let typed = signal(String::new());
    let set_typed = set.clone();
    numbers = numbers.child(
        row()
            .child(line("Drag the line on the histogram, or type it:", p.muted))
            .child(field(typed, "Value").w(px(80.0)).test_id("positive-type"))
            .child(
                small_button("Set", Kind::Plain, true, move || {
                    if let Ok(v) = typed.get_untracked().trim().replace(',', "").parse::<f64>() {
                        set_typed(v)
                    }
                })
                .test_id("positive-type-set"),
            ),
    );
    let left = column().gap(px(look::GAP_6)).child(chart).child(numbers);
    // A field whose outlines follow the line.
    let field_id = l
        .examples
        .first()
        .map(|e| e.field.clone())
        .or_else(|| {
            page.imaging
                .fields
                .iter()
                .find(|f| f.role == ImageRole::Sample && f.exclusion.is_none())
                .map(|f| f.id.clone())
        })
        .unwrap_or_default();
    let mut spec = OutlineSpec::new(
        page.g.project.clone().unwrap_or_default(),
        field_id.clone(),
        page.imaging.revision,
    );
    spec.threshold = value.map(|(v, m)| CellThreshold {
        channel: l.channel,
        value: v,
        method: m,
    });
    let label = l
        .examples
        .first()
        .map(|e| e.sample.clone())
        .unwrap_or_else(|| words::field_place(page.imaging, &field_id));
    let right = column()
        .gap(px(look::GAP_2))
        .child(a.cells.outlined(field_id, 250.0, None, Some(spec)))
        .child(
            row()
                .gap(px(look::GAP_4))
                .child(t(label))
                .child(line("· outlines follow the line", p.muted)),
        );
    let mut v = column().gap(px(look::GAP_8)).child(
        view()
            .flex_row()
            .flex_wrap()
            .items_start()
            .gap(px(look::GAP_12))
            .child(left)
            .child(right),
    );
    for (label, above) in [
        ("Just below the line", false),
        ("Just above the line", true),
    ] {
        let examples: Vec<&Example> = l.examples.iter().filter(|e| e.above == above).collect();
        if !examples.is_empty() {
            v = v.child(examples_row(page, a, l, label, &examples, value));
        }
    }
    v
}

/// Cells just below or above the line, each with its sample and value.
fn examples_row(
    page: &Page,
    a: &Actions,
    l: &MarkerLine,
    label: &str,
    examples: &[&Example],
    value: Option<(f64, CellThresholdMethod)>,
) -> View {
    let p = gp();
    let mut strip = view().flex_row().gap(px(look::GAP_6));
    for e in examples.iter().take(6) {
        let mut spec = OutlineSpec::new(
            page.g.project.clone().unwrap_or_default(),
            e.field.clone(),
            page.imaging.revision,
        );
        spec.threshold = value.map(|(v, m)| CellThreshold {
            channel: l.channel,
            value: v,
            method: m,
        });
        spec.selected = vec![e.cell];
        let crop = [
            (e.x - 30.0).max(0.0) as u32,
            (e.y - 30.0).max(0.0) as u32,
            60,
            60,
        ];
        strip = strip.child(
            column()
                .gap(px(1.0))
                .items_center()
                .child(
                    a.cells
                        .outlined(e.field.clone(), 62.0, Some(crop), Some(spec)),
                )
                .child(line(e.sample.clone(), p.muted))
                .child(t(number(e.value))),
        );
    }
    column()
        .gap(px(look::GAP_4))
        .child(t(label.to_string()).font_weight(FontWeight::MEDIUM))
        .child(strip)
}

/// A histogram in signed log units: bars, the control's cells as a faint
/// outline behind them, the line, and the suggestion as a dotted mark
/// once the line moved. With `on_set`, the line is set by eye: a click
/// puts it there, a drag moves it (Q522) and sets it where the drag ends.
pub fn histogram_view(
    h: &Histogram,
    control: Option<&Histogram>,
    value: Option<f64>,
    ghost: Option<f64>,
    colour: AdaptiveColor,
    (w, hh): (f32, f32),
    on_set: Option<Rc<dyn Fn(f64)>>,
) -> View {
    let p = gp();
    let (lo, hi) = match (h.edges.first(), h.edges.last()) {
        (Some(lo), Some(hi)) if hi > lo => (*lo, *hi),
        _ => (0.0, 1.0),
    };
    let x_of = move |u: f64| ((u - lo) / (hi - lo)).clamp(0.0, 1.0) as f32 * w;
    let plot_h = hh - 18.0;
    let mut plot = view().relative().w(px(w)).h(px(plot_h)).flex_none();
    if let Some(c) = control {
        let cmax = c.counts.iter().copied().max().unwrap_or(1).max(1) as f32;
        for (i, n) in c.counts.iter().enumerate() {
            if c.edges.len() <= i + 1 || *n == 0 {
                continue;
            }
            let (x0, x1) = (x_of(c.edges[i]), x_of(c.edges[i + 1]));
            let bh = plot_h * 0.9 * *n as f32 / cmax;
            plot = plot.child(
                view()
                    .absolute()
                    .left(px(x0))
                    .top(px(plot_h - bh))
                    .w(px((x1 - x0).max(1.0)))
                    .h(px(bh))
                    .border_1()
                    .border_color(p.muted)
                    .opacity(0.55),
            );
        }
    }
    if let Some(g) = ghost {
        let x = x_of(slog(g));
        let mut dots = view()
            .absolute()
            .left(px(x))
            .top(px(0.0))
            .h(px(plot_h))
            .w(px(1.0));
        for k in 0..((plot_h / 6.0) as i32) {
            dots = dots.child(
                view()
                    .absolute()
                    .top(px(k as f32 * 6.0))
                    .w(px(1.0))
                    .h(px(3.0))
                    .bg(p.muted),
            );
        }
        plot = plot.child(dots);
    }
    // The bars and the line, drawn from where the line is shown: the saved
    // or set value, or the pointer's while a drag moves it.
    let shown = signal(value);
    let hist = h.clone();
    plot = plot.child(dynamic(move || {
        bars_and_line(&hist, shown.get(), colour, x_of, (w, plot_h))
    }));
    // The axis: brightness at round numbers, each on one line and kept
    // inside the chart ("100,000" is wider than the gap between ticks
    // at the ends).
    let mut axis = view().relative().w(px(w)).h(px(16.0));
    let label_w = 64.0_f32.min(w);
    for tick in [10.0, 100.0, 1_000.0, 10_000.0, 100_000.0] {
        let u = slog(tick);
        if u < lo || u > hi {
            continue;
        }
        axis = axis.child(
            view()
                .absolute()
                .left(px((x_of(u) - label_w / 2.0).clamp(0.0, w - label_w)))
                .w(px(label_w))
                .child(
                    line(count(tick as u64), p.muted)
                        .number_of_lines(1)
                        .w_full()
                        .text_center(),
                ),
        );
    }
    // The bars, the line and the axis never take a press: a drag's place
    // is read in the chart itself (a responder's location is in the view
    // the press went down on).
    let mut chart = view()
        .w(px(w))
        .flex_none()
        .border_b(px(0.0))
        .child(
            plot.border_b(px(1.0))
                .border_b_color(p.line)
                .pointer_events(PointerEvents::None),
        )
        .child(axis.pointer_events(PointerEvents::None));
    if let Some(set) = on_set {
        let at = move |x: f32| value_at(x, w, (lo, hi));
        chart = chart
            .cursor(Cursor::ColResize)
            .test_id("positive-histogram")
            .claim_touches(TouchClaim::on_start())
            .keep_touches(true)
            .on_responder_grant(move |e: &ResponderEvent| shown.set(Some(at(e.location.x.0))))
            .on_responder_move(move |e: &ResponderEvent| shown.set(Some(at(e.location.x.0))))
            .on_responder_release(move |_: &ResponderEvent| {
                if let Some(v) = shown.get_untracked() {
                    set(v);
                }
            })
            .on_responder_terminate(move |_: &ResponderEvent| shown.set(value));
    }
    chart
}

/// The brightness at `x` points across a histogram `w` wide spanning
/// `lo..hi` in signed log units (never below 0).
pub fn value_at(x: f32, w: f32, (lo, hi): (f64, f64)) -> f64 {
    let share = f64::from((x / w.max(1.0)).clamp(0.0, 1.0));
    unslog(lo + share * (hi - lo)).max(0.0)
}

/// The histogram's bars, bright above the line, and the line with the
/// share above it.
fn bars_and_line(
    h: &Histogram,
    value: Option<f64>,
    colour: AdaptiveColor,
    x_of: impl Fn(f64) -> f32,
    (w, plot_h): (f32, f32),
) -> View {
    let p = gp();
    let max = h.counts.iter().copied().max().unwrap_or(1).max(1) as f32;
    let mut out = view()
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .w(px(w))
        .h(px(plot_h));
    for (i, n) in h.counts.iter().enumerate() {
        if h.edges.len() <= i + 1 || *n == 0 {
            continue;
        }
        let (x0, x1) = (x_of(h.edges[i]), x_of(h.edges[i + 1]));
        let bh = plot_h * *n as f32 / max;
        let above = value.is_some_and(|v| h.edges[i] >= slog(v));
        out = out.child(
            view()
                .absolute()
                .left(px(x0))
                .top(px(plot_h - bh))
                .w(px((x1 - x0 - 1.0).max(1.0)))
                .h(px(bh))
                .bg(colour)
                .opacity(if above { 0.95 } else { 0.4 }),
        );
    }
    if let Some(v) = value {
        let x = x_of(slog(v));
        out = out.child(
            view()
                .absolute()
                .left(px(x - 1.0))
                .top(px(0.0))
                .w(px(2.0))
                .h(px(plot_h))
                .bg(p.text)
                .test_id("positive-histogram-line"),
        );
        if let Some(s) = share_above(h, v) {
            out = out.child(
                view()
                    .absolute()
                    .left(px((x + 6.0).min(w - 60.0)))
                    .top(px(2.0))
                    .child(t(pct(s)).font_weight(FontWeight::SEMIBOLD)),
            );
        }
    }
    out
}

/// The saved lines: the shares, the lines by group, the double positive.
fn saved_view(page: &Page, a: &Actions, saved: &PositiveFacts) -> View {
    let p = gp();
    let c = &page.g.cells;
    let lines: &[MarkerLine] = match &c.lines {
        Some(Ok(l)) => l,
        _ => &[],
    };
    let mut tiles = row().gap(px(look::GAP_8));
    for s in &saved.thresholds {
        let share = lines
            .iter()
            .find(|l| l.channel == s.channel)
            .and_then(|l| share_above(&l.histogram, s.value));
        tiles = tiles.child(tile(
            share.map(pct).unwrap_or_else(|| "—".into()),
            &format!("{}+ cells", s.marker),
            None,
        ));
    }
    if let Some(q) = saved.quadrants {
        let n: u64 = q.iter().sum();
        if n > 0 {
            tiles = tiles.child(tile(pct(q[3] as f64 / n as f64), "both", None));
        }
    }
    let sentence: Vec<String> = saved
        .thresholds
        .iter()
        .map(|s| {
            let how = match s.method {
                CellThresholdMethod::Control => format!(
                    "from the no-primary control (99% of its {} cells below)",
                    count(s.control_cells.unwrap_or(0))
                ),
                CellThresholdMethod::Otsu => "from all cells (Otsu’s method)".into(),
                CellThresholdMethod::Manual => "set by eye".into(),
            };
            format!("{}: {}, {how}.", s.marker, number(s.value))
        })
        .collect();
    let hidden_note = if saved.groups_hidden {
        " Set with the group names hidden; names are shown again now."
    } else {
        ""
    };
    let mut results = column().gap(px(look::GAP_8)).child(tiles).child(
        t(format!("{}{hidden_note}", sentence.join(" ")))
            .max_w(px(WIDE))
            .test_id("positive-saved"),
    );
    // Each marker by group, now the names are shown.
    let mut figs = view().flex_row().flex_wrap().gap(px(look::GAP_12));
    for s in &saved.thresholds {
        if let Some(l) = lines.iter().find(|l| l.channel == s.channel) {
            let colour = colour_of(page, l.channel);
            let mut fig = column().gap(px(look::GAP_2));
            if l.groups.is_empty() {
                fig = fig.child(histogram_view(
                    &l.histogram,
                    Some(&l.control_histogram).filter(|h| !h.counts.is_empty()),
                    Some(s.value),
                    None,
                    colour,
                    (300.0, 120.0),
                    None,
                ));
            } else {
                for (group, h) in &l.groups {
                    fig = fig
                        .child(line(group.clone(), p.muted))
                        .child(histogram_view(
                            h,
                            None,
                            Some(s.value),
                            None,
                            colour,
                            (300.0, 70.0),
                            None,
                        ));
                }
            }
            figs = figs.child(fig.child(t(format!("{} brightness by group", s.marker))));
        }
    }
    if let (Some(scatter), [first, second, ..]) = (&saved.scatter, saved.thresholds.as_slice()) {
        figs = figs.child(
            column()
                .gap(px(look::GAP_2))
                .child(scatter_view(
                    scatter,
                    (first.value, second.value),
                    (300.0, 220.0),
                ))
                .child(t(format!("{} against {}", first.marker, second.marker))),
        );
    }
    results = results.child(figs);
    if let Some(table) = shares_table(page, saved) {
        results = results.child(table);
    }
    if let Some(table) = saved.fields_table.clone() {
        let open = a.cells.act(move |wb| wb.open_file(table.clone()));
        results = results.child(crate::quick::guided::view::result_table(
            "Positive cells by field",
            small_button("Open Table", Kind::Plain, true, move || open())
                .test_id("positive-open-fields"),
        ));
    }
    if let Some(table) = saved.cells_table.clone() {
        let open = a.cells.act(move |wb| wb.open_file(table.clone()));
        results = results.child(crate::quick::guided::view::result_table(
            "Cells",
            small_button("Open Table", Kind::Plain, true, move || open())
                .test_id("positive-open-cells"),
        ));
    }
    if saved.thresholds.len() >= 2 {
        results = results.child(double_view(page, a, saved));
    }
    let mut notes = column().gap(px(look::GAP_6)).child(ok_line(
        "One line per marker for the whole experiment; no field has its own.",
    ));
    if let Some(s) = saved
        .thresholds
        .iter()
        .find(|s| s.method == CellThresholdMethod::Control)
    {
        notes = notes.child(ok_line(format!(
            "The control has {} cells, over the 200 a line needs.",
            count(s.control_cells.unwrap_or(0))
        )));
    }
    for b in &saved.bleed_through {
        notes = notes.child(mark_line(Mark::Warn, super::check::bleed_line(b), true));
    }
    notes = notes.child(look_at_note(
        "Whether the line sits in the dip between dim and bright cells in both groups. A line inside one group’s bright cells moves its share a lot.",
    ));
    column().gap(px(look::GAP_8)).child(split(results, notes))
}

/// Each sample's shares: the record's, else those read for lines saved
/// before it kept them. A column per marker, then the double-positive
/// share out of what was chosen; controls are left out.
pub fn shares_table(page: &Page, saved: &PositiveFacts) -> Option<View> {
    let shares: &[facts::SampleShare] = if saved.sample_shares.is_empty() {
        match &page.g.cells.shares {
            Some(Ok(s)) => s,
            _ => &[],
        }
    } else {
        &saved.sample_shares
    };
    if shares.is_empty() {
        return None;
    }
    // The measures, in the lines' order, then both.
    let mut measures: Vec<(String, String)> = saved
        .thresholds
        .iter()
        .map(|s| (format!("positive_{}", s.channel), format!("{}+", s.marker)))
        .collect();
    if let Some(d) = &saved.double_positive {
        let name = |ch: u32| {
            saved
                .thresholds
                .iter()
                .find(|s| s.channel == ch)
                .map(|s| format!("{}+", s.marker))
                .unwrap_or_else(|| format!("channel {}+", ch + 1))
        };
        let [a, b] = d.channels;
        let label = match d.denominator {
            DoublePositiveDenominator::First => format!("{} of {}", name(b), name(a)),
            DoublePositiveDenominator::Second => format!("{} of {}", name(a), name(b)),
            DoublePositiveDenominator::All => "Both".to_string(),
        };
        measures.push(("double_positive".into(), label));
    }
    measures.retain(|(id, _)| shares.iter().any(|s| s.measure == *id));
    // The samples in Your samples' order.
    let s = &page.imaging.samples;
    let mut samples: Vec<String> = s
        .rows
        .iter()
        .map(|r| r.sample.clone())
        .filter(|n| shares.iter().any(|x| x.sample == *n))
        .collect();
    for x in shares {
        if !samples.contains(&x.sample) {
            samples.push(x.sample.clone());
        }
    }
    let group_of = |sample: &str| {
        s.group_factor.as_ref().and_then(|g| {
            s.rows
                .iter()
                .find(|r| r.sample == sample)
                .and_then(|r| r.factors.get(g).cloned())
        })
    };
    let group_head = s.group_factor.clone();
    // Narrow enough that a marker pair and both fit beside the checks.
    let (sample_w, group_w, cells_w, share_w) = (96.0, 72.0, 64.0, 108.0);
    let mut head = table_row(true, false).child(super::cell(Some(sample_w), bold("Sample")));
    if let Some(g) = &group_head {
        head = head.child(super::cell(Some(group_w), bold(g.clone())));
    }
    head = head.child(numeric_cell(cells_w, bold("Cells")));
    for (_, label) in &measures {
        head = head.child(numeric_cell(share_w, bold(label.clone())));
    }
    let mut table = table_box().test_id("positive-shares").child(head);
    for (i, sample) in samples.iter().enumerate() {
        let of = |id: &str| {
            shares
                .iter()
                .find(|x| x.sample == *sample && x.measure == id)
        };
        // All the sample's cells: the first marker's denominator.
        let cells = measures
            .iter()
            .filter(|(id, _)| id.starts_with("positive_"))
            .find_map(|(id, _)| of(id))
            .map(|x| count(x.denominator))
            .unwrap_or_else(|| "—".into());
        let mut r = table_row(false, i % 2 == 1).child(super::cell(
            Some(sample_w),
            super::cell_text(sample.clone()),
        ));
        if group_head.is_some() {
            r = r.child(super::cell(
                Some(group_w),
                super::cell_text(group_of(sample).unwrap_or_default()),
            ));
        }
        r = r.child(numeric_cell(cells_w, t(cells)));
        for (id, _) in &measures {
            let v = of(id)
                .and_then(|x| x.share)
                .map(pct)
                .unwrap_or_else(|| "—".into());
            r = r.child(numeric_cell(share_w, t(v)));
        }
        table = table.child(r);
    }
    let width = sample_w
        + if group_head.is_some() { group_w } else { 0.0 }
        + cells_w
        + share_w * measures.len() as f32;
    Some(
        column()
            .gap(px(look::GAP_4))
            .child(t("Each sample").font_weight(FontWeight::MEDIUM))
            .child(scrolling_table(table, width)),
    )
}

/// The two markers against each other, each cell a dot.
fn scatter_view(points: &[[f64; 2]], lines: (f64, f64), (w, h): (f32, f32)) -> View {
    let p = gp();
    let (mut lo, mut hi) = (f64::MAX, f64::MIN);
    for pt in points {
        for v in pt {
            lo = lo.min(*v);
            hi = hi.max(*v);
        }
    }
    if hi.partial_cmp(&lo) != Some(std::cmp::Ordering::Greater) {
        lo = 0.0;
        hi = 1.0;
    }
    let x_of = |u: f64| ((u - lo) / (hi - lo)).clamp(0.0, 1.0) as f32 * (w - 4.0);
    let y_of = |u: f64| (h - 4.0) - ((u - lo) / (hi - lo)).clamp(0.0, 1.0) as f32 * (h - 4.0);
    let mut plot = view()
        .relative()
        .w(px(w))
        .h(px(h))
        .flex_none()
        .border_1()
        .border_color(p.line)
        .rounded(px(look::CONTROL_RADIUS))
        .overflow_hidden()
        .test_id("positive-scatter");
    for pt in points.iter().take(1500) {
        plot = plot.child(
            view()
                .absolute()
                .left(px(x_of(pt[0])))
                .top(px(y_of(pt[1])))
                .size(px(2.0))
                .rounded_full()
                .bg(p.muted)
                .opacity(0.6),
        );
    }
    let (lx, ly) = (x_of(slog(lines.0)), y_of(slog(lines.1)));
    plot.child(
        view()
            .absolute()
            .left(px(lx))
            .top(px(0.0))
            .w(px(1.0))
            .h(px(h))
            .bg(p.text),
    )
    .child(
        view()
            .absolute()
            .top(px(ly))
            .left(px(0.0))
            .h(px(1.0))
            .w(px(w))
            .bg(p.text),
    )
}

/// The double-positive share and its denominator (question 513).
fn double_view(page: &Page, a: &Actions, saved: &PositiveFacts) -> View {
    let p = gp();
    let [first, second] = [&saved.thresholds[0], &saved.thresholds[1]];
    let denominator = saved
        .double_positive
        .as_ref()
        .map(|d| d.denominator)
        .unwrap_or_default();
    let busy = page.sending() || page.g.running.is_some();
    let pick =
        |d: DoublePositiveDenominator| a.cells.act(move |wb| wb.images_double_denominator(d));
    let (pf, pa, ps) = (
        pick(DoublePositiveDenominator::First),
        pick(DoublePositiveDenominator::All),
        pick(DoublePositiveDenominator::Second),
    );
    let both = format!("{}+ {}+", first.marker, second.marker);
    let main = saved.double_share().map(|s| match denominator {
        DoublePositiveDenominator::First => format!(
            "{} of {}+ cells are {}+.",
            pct(s),
            first.marker,
            second.marker
        ),
        DoublePositiveDenominator::Second => format!(
            "{} of {}+ cells are {}+.",
            pct(s),
            second.marker,
            first.marker
        ),
        DoublePositiveDenominator::All => format!("{} of all cells are {both}.", pct(s)),
    });
    let other = saved
        .double_shares
        .as_ref()
        .and_then(|s| match denominator {
            DoublePositiveDenominator::All => s
                .first
                .map(|v| format!("That is {} of {}+ cells.", pct(v), first.marker)),
            _ => s.all.map(|v| format!("That is {} of all cells.", pct(v))),
        });
    column()
        .gap(px(look::GAP_6))
        .max_w(px(WIDE))
        .test_id("positive-double")
        .child(bold(format!("{} and {}", first.marker, second.marker)))
        .child(
            row()
                .gap(px(look::GAP_4))
                .child(t("Share out of"))
                .child(pill(
                    &format!("{}+ cells", first.marker),
                    denominator == DoublePositiveDenominator::First,
                    move || {
                        if !busy {
                            pf()
                        }
                    },
                ))
                .child(pill(
                    "All cells",
                    denominator == DoublePositiveDenominator::All,
                    move || {
                        if !busy {
                            pa()
                        }
                    },
                ))
                .child(pill(
                    &format!("{}+ cells", second.marker),
                    denominator == DoublePositiveDenominator::Second,
                    move || {
                        if !busy {
                            ps()
                        }
                    },
                )),
        )
        .children(main.map(|m| t(m).font_weight(FontWeight::SEMIBOLD)))
        .children(other.map(|o| line(o, p.muted)))
        .child(mark_line(
            Mark::Warn,
            format!(
                "In tissue a cell can look double-positive when a neighbour carries the other marker: {} cells can wrap {} cells. Look at examples before reading much into it.",
                second.marker, first.marker
            ),
            true,
        ))
}

pub fn positive_footer(page: &Page, a: &Actions) -> View {
    if super::skipped_step(page, GuidedStepId::PositiveCells) {
        return super::skipped_footer(a);
    }
    let c = &page.g.cells;
    let busy = page.sending() || page.g.running.is_some();
    if !crate::quick::guided::finished(page.status(GuidedStepId::CheckCells)) {
        return bar(
            Mark::Warn,
            "Check the cells first.".into(),
            vec![small_button("Continue", Kind::Primary, false, || {}).test_id("guided-continue")],
        );
    }
    let saved = facts::positive(page.analysis);
    let done = crate::quick::guided::finished(page.status(GuidedStepId::PositiveCells))
        && !saved.thresholds.is_empty();
    if done && !c.editing_lines {
        let (change, open) = (a.cells.act(|wb| wb.images_edit_lines(true)), a.open.clone());
        let n = saved.thresholds.len();
        return bar(
            Mark::Ok,
            if n == 1 {
                "The line is saved".into()
            } else if n == 2 {
                "Both lines saved".into()
            } else {
                format!("All {n} lines saved")
            },
            vec![
                small_button("Change…", Kind::Plain, !busy, move || change())
                    .test_id("positive-change"),
                small_button("Continue", Kind::Primary, !busy, move || {
                    open(GuidedStepId::CompareGroups)
                })
                .test_id("guided-continue"),
            ],
        );
    }
    let lines: &[MarkerLine] = match &c.lines {
        Some(Ok(l)) => l,
        _ => {
            return bar(
                Mark::Busy,
                "Reading each marker’s cells".into(),
                vec![
                    small_button("Save the Lines", Kind::Primary, false, || {})
                        .test_id("positive-save"),
                ],
            );
        }
    };
    if lines.is_empty() {
        let open = a.open.clone();
        return bar(
            Mark::Note,
            "No marker is measured.".into(),
            vec![
                small_button("Continue", Kind::Primary, !busy, move || {
                    open(GuidedStepId::CompareGroups)
                })
                .test_id("guided-continue"),
            ],
        );
    }
    let shown = c.shown.min(lines.len() - 1);
    let l = &lines[shown];
    let missing: Vec<&str> = lines
        .iter()
        .filter(|l| {
            !c.drafts.contains_key(&l.channel)
                && (l.suggestion.is_none() || l.weak && l.method == CellThresholdMethod::Otsu)
        })
        .map(|l| l.label.as_str())
        .collect();
    let message = match value_of(page, l) {
        Some((v, m)) if missing.is_empty() || !missing.contains(&l.label.as_str()) => {
            let next = lines
                .get(shown + 1)
                .map(|n| format!(" {} is next.", n.label))
                .unwrap_or_default();
            format!("{}: {}, {}.{next}", l.label, number(v), source_words(m))
        }
        _ => format!(
            "Set {}’s line: drag it on the histogram or type a value.",
            l.label
        ),
    };
    let mut buttons = Vec::new();
    if done {
        let back = a.cells.act(|wb| wb.images_edit_lines(false));
        buttons.push(
            small_button("Cancel", Kind::Plain, true, move || back()).test_id("positive-cancel"),
        );
    }
    if shown + 1 < lines.len() {
        let next = a.cells.act(move |wb| wb.images_show_line(shown + 1));
        buttons.push(
            small_button("Next Marker", Kind::Plain, true, move || next()).test_id("positive-next"),
        );
    }
    let save = a.cells.act(|wb| {
        if let Err(e) = wb.images_save_lines() {
            wb.guide.images.update(|g| g.error = Some(e));
        }
    });
    buttons.push(
        small_button(
            if lines.len() == 1 {
                "Save the Line"
            } else {
                "Save the Lines"
            },
            Kind::Primary,
            !busy && missing.is_empty() && !c.loading_lines,
            move || save(),
        )
        .test_id("positive-save"),
    );
    super::plain_bar(message, buttons)
}

/// The rail's line for Positive cells.
pub fn positive_rail(page: &Page) -> Option<String> {
    let saved = facts::positive(page.analysis);
    if saved.thresholds.is_empty() {
        return None;
    }
    let names: Vec<&str> = saved.thresholds.iter().map(|s| s.marker.as_str()).collect();
    let from = if saved
        .thresholds
        .iter()
        .all(|s| s.method == CellThresholdMethod::Control)
    {
        ", from the control"
    } else {
        ""
    };
    Some(format!(
        "{} {}{from}",
        words::and_list(&names),
        if names.len() == 1 { "line" } else { "lines" }
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drag_across_the_histogram_reads_brightness_on_the_log_scale() {
        let span = (0.0, slog(10_000.0));
        assert_eq!(value_at(0.0, 400.0, span), 0.0);
        assert!((value_at(400.0, 400.0, span) - 10_000.0).abs() < 1e-6);
        // Halfway along a log scale is about the square root.
        assert!((value_at(200.0, 400.0, span) - 99.0).abs() < 1.5);
        // Past either end stays at the ends.
        assert_eq!(value_at(-30.0, 400.0, span), 0.0);
        assert!((value_at(460.0, 400.0, span) - 10_000.0).abs() < 1e-6);
    }
}
