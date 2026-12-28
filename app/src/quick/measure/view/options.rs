//! Options… (`graph-options`): a dialog over the window, as a Guide
//! figure's (Q1378): the figure on the left, its options on the right
//! (colours for every figure of the session, the kind and the dots' size,
//! the line and the bar, the marks, the axis and its ends, the groups'
//! order and names, the text), Reset to Sandhill's, Preview, Cancel and
//! Keep under them. A change draws nothing: Preview draws the figure with
//! the options as they are, quietly, and Keep keeps them and runs the
//! table again. The table and the test are not touched, and the page under
//! the dialog stays where it was scrolled (until Q1378, the options took
//! the result's place and drew again half a second after each change,
//! Q831).

use std::rc::Rc;

use nsh_core::element::desktop::{MenuItem, popup_menu};
use nsh_core::prelude::*;
use sandhill_proto::{
    FigureAsDrawn, GroupFigureOptions, Known, OKABE_ITO_GROUPS, OneRowIs, RepeatIs,
};

use super::grid::group_colour;
use super::{Actions, PageData, track};
use crate::guide::figures;
use crate::icons::icon;
use crate::look;
use crate::quick::guided::images::view::swatch;
use crate::quick::guided::view::{bold, column, t};
use crate::quick::measure::{MeasureUi, OptionsDraft, words};
use crate::quick::measure::{colours, several, spec, two_way};
use crate::quick::view::{field, gp, line, options_dialog, pill};
use crate::welcome::widgets::checkbox;
use crate::workbench::Workbench;

/// A choice: its words, whether it is picked, what it does.
type Choice = (String, bool, Rc<dyn Fn()>);

/// A label's width in the options' columns.
const LABEL: f32 = 96.0;

/// Which end of the axis a field holds.
#[derive(Clone, Copy)]
enum AxisEnd {
    From,
    To,
}

/// The tests that rank the values: their figures draw the median with
/// the quartiles unless Line at says otherwise (section 4).
fn ranks(test: Option<sandhill_proto::GroupTest>) -> bool {
    use sandhill_proto::GroupTest::*;
    matches!(test, Some(Kruskal | Friedman | MannWhitney | Wilcoxon))
}

fn draft(ui: MeasureUi) -> Option<OptionsDraft> {
    ui.options.get()
}

/// Changes the options; nothing draws until Preview or Keep (Q1378).
fn change(ui: MeasureUi, _: &Actions, f: impl Fn(&mut GroupFigureOptions)) {
    ui.options.update(|o| {
        if let Some(d) = o.as_mut() {
            f(&mut d.options);
        }
    });
}

/// The dialog over the window while a typed table's Options… is open.
/// Mounted once, beside the window's other cards; only another opening
/// makes it again.
pub fn dialog(wb: &Workbench) -> AnyElement {
    let wb = wb.clone();
    let open = wb.guide.measure_options;
    dynamic(move || {
        let name = open.get()?;
        untracked(|| {
            let (d, a, ui) = wb.measure_options_parts(&name)?;
            ui.options
                .with(Option::is_some)
                .then(|| card(&Rc::new(d), &a, ui))
        })
    })
    .into_element()
}

/// A dropdown's face; its menu of `items`.
fn dropdown(value: &str, width: f32, id: &str, items: Vec<Choice>) -> View {
    let p = gp();
    view()
        .flex_row()
        .items_center()
        .flex_none()
        .w(px(width))
        .h(move || px(look::control_row()))
        .px(px(look::GAP_6))
        .gap(px(look::GAP_4))
        .rounded(px(look::CONTROL_RADIUS))
        .border(px(look::HAIRLINE))
        .border_color(p.line)
        .role(AccessibilityRole::Button)
        .label(value.to_string())
        .test_id(id)
        .on_press(move || {
            let menu = items
                .iter()
                .map(|(label, on, act)| {
                    let act = act.clone();
                    MenuItem::new(label.clone())
                        .checked(*on)
                        .on_select(move || act())
                })
                .collect();
            drop(popup_menu(menu));
        })
        .child(
            t(value.to_string())
                .number_of_lines(1)
                .flex_1()
                .min_w(px(0.0)),
        )
        .child(icon("chevron.down", look::icon_tick, p.muted))
}

/// A label and its control.
fn option_row(label: &str, control: impl IntoElement) -> View {
    let p = gp();
    view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_6))
        .min_h(move || px(look::row()))
        .child(line(label.to_string(), p.muted).w(px(LABEL)).flex_none())
        .child(control)
}

fn group(name: &str) -> View {
    view().pt(px(look::GAP_6)).child(bold(name.to_string()))
}

/// The dialog: the figure, the options and the buttons.
pub(crate) fn card(d: &Rc<PageData>, a: &Actions, ui: MeasureUi) -> View {
    let p = gp();
    // The typed fields follow into the options as they change.
    let fa = a.clone();
    effect(move || {
        let name = ui.axis_name.get();
        let name = (!name.trim().is_empty()).then(|| name.trim().to_string());
        if draft(ui).is_some_and(|d| d.options.axis_name != name) {
            untracked(|| change(ui, &fa, |o| o.axis_name = name.clone()));
        }
    });
    let fa = a.clone();
    effect(move || {
        let title = ui.title.get();
        let title = (!title.trim().is_empty()).then(|| title.trim().to_string());
        if draft(ui).is_some_and(|d| d.options.title != title) {
            untracked(|| change(ui, &fa, |o| o.title = title.clone()));
        }
    });
    let fa = a.clone();
    effect(move || {
        let size = ui.text_size.get().trim().parse::<f64>().ok();
        if let Some(size) = size.filter(|s| (6.0..=40.0).contains(s))
            && draft(ui).is_some_and(|d| d.options.text_size != size)
        {
            untracked(|| change(ui, &fa, |o| o.text_size = size));
        }
    });
    for (text, end) in [(ui.axis_from, AxisEnd::From), (ui.axis_to, AxisEnd::To)] {
        let fa = a.clone();
        effect(move || {
            let typed = text.get();
            // Empty is automatic; anything else waits until it is a number.
            let value = match typed.trim() {
                "" => Some(None),
                t => t
                    .replace(',', ".")
                    .parse::<f64>()
                    .ok()
                    .filter(|v| v.is_finite())
                    .map(Some),
            };
            let Some(value) = value else { return };
            let now = draft(ui).map(|d| match end {
                AxisEnd::From => d.options.axis_from,
                AxisEnd::To => d.options.axis_to,
            });
            if now.is_some_and(|now| now != value) {
                untracked(|| {
                    change(ui, &fa, |o| match end {
                        AxisEnd::From => o.axis_from = value,
                        AxisEnd::To => o.axis_to = value,
                    })
                });
            }
        });
    }
    let label = spec::figure_name(&d.file, &d.facts);
    // Several measures: as wide as their panels want, as on the result.
    let width = d
        .facts
        .several
        .as_ref()
        .map_or(figures::FIGURE_MAX_WIDTH, |s| {
            (220.0 * s.measures.len() as f32 + 60.0)
                .min(d.middle.max(figures::FIGURE_MAX_WIDTH))
                .max(figures::FIGURE_MAX_WIDTH)
        });
    let figure = column()
        .gap(px(look::GAP_6))
        .w(px(width))
        .flex_none()
        .child(dynamic(move || {
            // A figure wider than the usual frame keeps its own shape.
            let shape = ui.outcome.with(|o| {
                o.as_ref()
                    .and_then(|o| o.spec.figure.as_ref())
                    .map(|f| (f.width / f.height) as f32)
            });
            let mut frame = figures::frame();
            if let Some(ratio) = shape.filter(|r| *r > 1.6) {
                frame = frame.max_w(px(width)).aspect_ratio(ratio);
            }
            let frame = frame.test_id("measure-options-figure");
            match ui.figure.get() {
                Some(url) => frame.child(image(url).w_full().h_full().object_fit(ResizeMode::Contain)),
                None => frame.child(line("Drawing the figure…", p.muted)),
            }
        }))
        .child(dynamic(move || {
            let sentence = ui
                .outcome
                .with(|o| o.as_ref().map(|o| words::typographic(&o.sentence)))
                .unwrap_or_default();
            line(
                format!(
                    "{sentence} For a paper, Save… in the plot window draws this figure again at the size, resolution and format you pick: PDF, SVG, PNG or TIFF."
                ),
                p.muted,
            )
        }));
    let controls = controls(d, a, ui).flex_1().min_w(px(COLUMN));
    let status = dynamic(move || {
        let draft = draft(ui)?;
        let words = if ui.live.with(|l| l.out) {
            "Drawing…"
        } else if draft.options != draft.drawn {
            options_dialog::CHANGED
        } else {
            ""
        };
        Some(options_dialog::status(words, "measure-options-status"))
    });
    let cancel = a.clone();
    options_dialog::dialog(options_dialog::Frame {
        id: "measure-graph-options".into(),
        head: options_dialog::head("Graph options".into(), Some(label), status).into_element(),
        figure: figure.into_element(),
        column: controls.into_element(),
        width: width + look::GAP_12 + 2.0 * COLUMN + look::GAP_12,
        below: None,
        foot: foot(a, ui).into_element(),
        cancel: Rc::new(move || close(&cancel, ui, false)),
    })
}

/// One of the options' two columns.
const COLUMN: f32 = 330.0;

/// Preview: the figure drawn quietly with the options as they are.
pub(crate) fn preview(a: &Actions, ui: MeasureUi) {
    let Some(d) = ui.options.get_untracked() else {
        return;
    };
    ui.options.update(|o| {
        if let Some(o) = o.as_mut() {
            o.drawn = o.options.clone();
        }
    });
    (a.redraw)(d.options);
}

/// Keep, Cancel or Escape: the dialog closes, and the options kept or the
/// figure drawn again as it was when Preview drew it otherwise.
pub(crate) fn close(a: &Actions, ui: MeasureUi, keep: bool) {
    let Some(d) = ui.options.get_untracked() else {
        return;
    };
    ui.options.set(None);
    (a.show_options)(false);
    if keep {
        (a.keep_options)(d.options);
    } else if d.drawn != d.before {
        (a.cancel_options)(d.before);
    }
}

/// The figure's axis with these options: `even`, `doubling` or `tenfold`, that
/// of ratios unless they say.
fn scale<'a>(o: &'a GroupFigureOptions, facts: &sandhill_proto::MeasureFacts) -> &'a str {
    let ratios = facts.compare_as == sandhill_proto::CompareAs::Ratios;
    let own = if ratios { "doubling" } else { "even" };
    o.axis.as_deref().unwrap_or(own)
}

/// Why the figure is drawn without an end that is typed for its axis, as
/// `stats.R`'s `typed_ends` has it: an axis in steps has no 0 or less, and no
/// end cuts columns off their foot at 0 (Juanjose, 2026-12-28).
fn ends_not_used(o: &GroupFigureOptions, scale: &str) -> Option<String> {
    let mut ends: Vec<f64> = [o.axis_from, o.axis_to].into_iter().flatten().collect();
    let why = if scale != "even" {
        ends.retain(|end| *end <= 0.0);
        "This axis has no 0 or less"
    } else if o.kind == "bars" {
        // The lower of two is the one that would cut a foot under columns
        // that stand up, the higher one over those that hang down.
        let lowest = o.axis_from.unwrap_or(f64::NEG_INFINITY);
        let highest = o.axis_to.unwrap_or(f64::INFINITY);
        let (lowest, highest) = (lowest.min(highest), lowest.max(highest));
        ends.retain(|end| (*end == lowest && *end > 0.0) || (*end == highest && *end < 0.0));
        "Columns start at 0"
    } else {
        return None;
    };
    let said: Vec<String> = ends.iter().map(|end| super::number_text(*end)).collect();
    let be = if said.len() == 1 { "is" } else { "are" };
    (!said.is_empty())
        .then(|| format!("{why}: {} {be} not used.", said.join(" and ")).replace('-', "−"))
}

/// Whose dots the figure joins by a line, if any: those of an experiment
/// that holds every group (the means of its wells, where each row is one),
/// or of a subject followed down its column. None for the one-way ANOVA
/// without the experiments, which takes each value for itself.
fn joined(facts: &sandhill_proto::MeasureFacts) -> Option<&'static str> {
    if facts.two_way.is_some() {
        return match two_way::repeat_is(facts)? {
            RepeatIs::Experiment => Some("experiment"),
            RepeatIs::Subject => Some("subject"),
            RepeatIs::Sample | RepeatIs::Repeat => None,
        };
    }
    let one = facts.one_row_is.as_ref().and_then(Known::usable)?;
    let joined = one == &OneRowIs::Well || several::inside(facts);
    joined.then_some("experiment")
}

/// The options' left column, drawn again as the options change.
fn left_controls(d: &Rc<PageData>, a: &Actions, ui: MeasureUi) -> Option<View> {
    let draft = draft(ui)?;
    let o = draft.options.clone();
    // X and Y's figures (phase 3) take the colours, the dot size, the
    // axis's name and the text; the groups' kinds, bars and marks do not
    // apply to them. Survival curves and counts' bars (phase 4) have no
    // dots either.
    let lines_or_bars = d.facts.survival.is_some() || d.facts.counts.is_some();
    let xy = d.facts.xy.is_some() || lines_or_bars;
    let joined = joined(&d.facts).filter(|_| !xy);
    let act = |f: Rc<dyn Fn(&mut GroupFigureOptions)>| -> Rc<dyn Fn()> {
        let a = a.clone();
        Rc::new(move || change(ui, &a, |o| f(o)))
    };
    // Colours, for every figure in this session.
    let coloured = ui.grid.with(|g| colours::names(&d.facts, g));
    let ours = colours::in_order(&coloured, colours::sandhill(&d.facts));
    let okabe = colours::in_order(&coloured, &OKABE_ITO_GROUPS);
    let now = colours::scheme(&d.facts, &o, &coloured);
    let scheme = dropdown(
        now,
        150.0,
        "measure-colours",
        vec![
            (
                "Sandhill’s".into(),
                now == "Sandhill’s",
                act(Rc::new(move |o| o.colours = ours.clone())),
            ),
            (
                "Colour-blind safe".into(),
                now == "Colour-blind safe",
                act(Rc::new(move |o| o.colours = okabe.clone())),
            ),
        ],
    );
    let mut swatches = view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(look::GAP_6));
    let shown = (ui.grid).with(|g| colours::shown(&d.facts_with(&o), g));
    for (i, g) in coloured.iter().enumerate() {
        let colour = group_colour(&d.facts, &shown, g, i);
        // Square and name wrap as one; a name longer than the column folds.
        swatches = swatches.child(
            view()
                .flex_row()
                .items_center()
                .max_w_full()
                .gap(px(look::GAP_6))
                .child(swatch(colour).test_id(&format!("measure-colour-{i}")))
                .child(
                    t(g.clone())
                        .flex_shrink(1.0)
                        .min_w(px(0.0))
                        .test_id(&format!("measure-colour-name-{i}")),
                ),
        );
    }
    // Each track as wide as its choices, not the column.
    let pills = |choices: Vec<Choice>| {
        let mut row = track();
        for (label, on, act) in choices {
            row = row.child(pill(&label, on, move || act()));
        }
        view().items_start().child(row)
    };
    let kind = |k: &'static str| act(Rc::new(move |o| o.kind = k.to_string()));
    let bar = |b: &'static str| act(Rc::new(move |o| o.bar = b.to_string()));
    let marks = |m: &'static str| act(Rc::new(move |o| o.marks = m.to_string()));
    let bar_label = match o.bar.as_str() {
        "sd" => "SD",
        "sem" => "SEM",
        _ => "95% interval of the mean",
    };
    let mut left = column()
        .gap(px(look::GAP_4))
        .w(px(330.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_6))
                .child(bold("Colours"))
                .child(t("For every figure in this project").text_color(gp().muted)),
        )
        .child(scheme)
        .child(swatches)
        .child((!xy).then(|| group("Kind")))
        .child((!xy).then(|| {
            pills(vec![
                ("Dots".into(), o.kind == "dots", kind("dots")),
                ("Bars".into(), o.kind == "bars", kind("bars")),
                ("Box".into(), o.kind == "box", kind("box")),
                ("Violin".into(), o.kind == "violin", kind("violin")),
            ])
        }));
    if let Some(one) = joined {
        let join = a.clone();
        left = left.child(checkbox(
            o.join,
            &format!("Join each {one}’s dots"),
            move |on| change(ui, &join, |o| o.join = on),
        ));
    }
    let dot = |size: &'static str| act(Rc::new(move |o| o.dot_size = size.to_string()));
    let dot_label = match o.dot_size.as_str() {
        "small" => "Small",
        "large" => "Large",
        _ => "Medium",
    };
    if lines_or_bars {
        return Some(left);
    }
    left = left.child(option_row(
        "Dot size",
        dropdown(
            dot_label,
            110.0,
            "measure-dot-size",
            vec![
                ("Small".into(), o.dot_size == "small", dot("small")),
                ("Medium".into(), dot_label == "Medium", dot("medium")),
                ("Large".into(), o.dot_size == "large", dot("large")),
            ],
        ),
    ));
    if xy {
        return Some(left);
    }
    // The line: as asked, or the median for a rank test and the mean
    // otherwise; the median's bar is always the quartiles.
    let test = ui.outcome.with(|o| o.as_ref().and_then(|o| o.spec.test));
    let median = o.line_at.as_deref().map_or(ranks(test), |l| l == "median");
    let line_at = |l: &'static str| act(Rc::new(move |o| o.line_at = Some(l.to_string())));
    let bars: Vec<Choice> = if median {
        vec![("The quartiles".into(), true, Rc::new(|| {}))]
    } else {
        vec![
            ("95% interval of the mean".into(), o.bar == "ci", bar("ci")),
            ("SD".into(), o.bar == "sd", bar("sd")),
            ("SEM".into(), o.bar == "sem", bar("sem")),
        ]
    };
    let too_many =
        (ui.outcome).with(|o| o.as_ref().and_then(|o| two_way::too_many_to_mark(&o.spec)));
    left = left
        .child(group("Middle and spread"))
        .child(option_row(
            "Line at",
            dropdown(
                if median { "The median" } else { "The mean" },
                190.0,
                "measure-line-at",
                vec![
                    ("The mean".into(), !median, line_at("mean")),
                    ("The median".into(), median, line_at("median")),
                ],
            ),
        ))
        .child(option_row(
            "Bar shows",
            dropdown(
                if median { "The quartiles" } else { bar_label },
                190.0,
                "measure-bar",
                bars,
            ),
        ))
        .child(group("Marks over the groups"));
    // The figure marks none of them, so there is nothing to choose.
    if let Some(n) = too_many {
        let said = format!(
            "{n} comparisons are too many to mark on the figure. Their p-values are in the table."
        );
        return Some(left.child(t(said).text_color(gp().muted)));
    }
    let marks_above = a.clone();
    left = left
        .child(pills(vec![
            ("p-values".into(), o.marks == "p", marks("p")),
            ("Stars".into(), o.marks == "stars", marks("stars")),
            ("None".into(), o.marks == "none", marks("none")),
        ]))
        .child(checkbox(
            o.significant_only,
            "Leave out those above 0.05",
            move |on| change(ui, &marks_above, |o| o.significant_only = on),
        ));
    Some(left)
}

/// The options: the left column and the axis's scale and the caption
/// drawn again as they change; the typed fields stay, so they keep the
/// keyboard while their text changes the options.
fn controls(d: &Rc<PageData>, a: &Actions, ui: MeasureUi) -> View {
    // X and Y: X's axis is the curve's own (tenfold for a dose), and the
    // series keep their order and names; survival and counts likewise.
    let xy = d.facts.xy.is_some() || d.facts.survival.is_some() || d.facts.counts.is_some();
    let (ld, la) = (d.clone(), a.clone());
    let left = view().child(dynamic(move || left_controls(&ld, &la, ui)));
    let (sd, sa) = (d.clone(), a.clone());
    let scale = view().child(dynamic(move || {
        let o = draft(ui)?.options;
        let scale = scale(&o, &sd.facts);
        let mut row = track();
        for (label, key) in [
            ("Doubling", "doubling"),
            ("Tenfold", "tenfold"),
            ("Even", "even"),
        ] {
            let a = sa.clone();
            row = row.child(pill(label, scale == key, move || {
                change(ui, &a, |o| o.axis = Some(key.to_string()))
            }));
        }
        Some(row)
    }));
    let (oa, nd, na, od) = (a.clone(), d.clone(), a.clone(), d.clone());
    let (ca, ed) = (a.clone(), d.clone());
    let ends = d.facts.several.is_none() && !xy;
    let caption = view().child(dynamic(move || {
        let o = draft(ui)?.options;
        let ca = ca.clone();
        Some(checkbox(
            o.caption,
            "What the dots, line and bar are",
            move |on| change(ui, &ca, |o| o.caption = on),
        ))
    }));
    let right = column()
        .gap(px(look::GAP_4))
        .w(px(330.0))
        .child(bold("Axis"))
        .child((!xy).then(|| option_row("Scale", scale)))
        .child(view().child(dynamic(move || {
            let same = |now: &GroupFigureOptions, then: &GroupFigureOptions| {
                (&now.axis, &now.kind, &now.line_at) == (&then.axis, &then.kind, &then.line_at)
            };
            let said = as_drawn(ui, same)?.no_place;
            (!said.is_empty()).then(|| super::check(format!("{said} Even draws them all."), true))
        })))
        .child(option_row(
            "Name",
            field(ui.axis_name, &axis_placeholder(&d.facts))
                .w(px(200.0))
                .test_id("measure-axis-name"),
        ))
        // Several measures keep each panel's own axis: no ends to type.
        .child(ends.then(|| {
            option_row(
                "From, to",
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(look::GAP_6))
                    .child(
                        field(ui.axis_from, "Automatic")
                            .w(px(97.0))
                            .test_id("measure-axis-from"),
                    )
                    .child(
                        field(ui.axis_to, "Automatic")
                            .w(px(97.0))
                            .test_id("measure-axis-to"),
                    ),
            )
        }))
        .child(view().child(dynamic(move || {
            // Of the numbers as they are typed: no figure need be drawn first.
            let o = draft(ui).filter(|_| ends)?.options;
            Some(super::check(
                ends_not_used(&o, self::scale(&o, &ed.facts))?,
                true,
            ))
        })))
        .child(view().child(dynamic(move || {
            let same = |now: &GroupFigureOptions, then: &GroupFigureOptions| {
                (&now.axis, now.axis_from, now.axis_to)
                    == (&then.axis, then.axis_from, then.axis_to)
            };
            let drawn = as_drawn(ui, same)?;
            let cut = [drawn.below, drawn.above].into_iter();
            Some(column().children(cut.filter(|s| !s.is_empty()).map(|s| super::check(s, true))))
        })))
        .child((!xy).then(|| group("Groups")))
        .child(view().child(dynamic(move || {
            if xy {
                return None;
            }
            let o = draft(ui)?.options;
            let a = oa.clone();
            // With several measures, the order is the first measure's mean.
            let by = match od.facts.several.as_ref() {
                Some(s) => format!("By {}’s mean", s.measures[0]),
                None => "By the mean".into(),
            };
            let (lowest, highest) = (
                format!("{by}, lowest first"),
                format!("{by}, highest first"),
            );
            let order = |key: &'static str| -> Rc<dyn Fn()> {
                let a = a.clone();
                Rc::new(move || change(ui, &a, |o| o.order = key.to_string()))
            };
            let now = match o.order.as_str() {
                "mean_up" => lowest.as_str(),
                "mean_down" => highest.as_str(),
                _ => "As in the table",
            };
            Some(option_row(
                "Order",
                dropdown(
                    now,
                    200.0,
                    "measure-order",
                    vec![
                        (
                            "As in the table".into(),
                            now == "As in the table",
                            order("table"),
                        ),
                        (lowest.clone(), o.order == "mean_up", order("mean_up")),
                        (highest.clone(), o.order == "mean_down", order("mean_down")),
                    ],
                ),
            ))
        })))
        .child((!xy).then(|| view().child(dynamic(move || names(&nd, &na, ui)))))
        .child(group("Text"))
        .child(option_row(
            "Size",
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_6))
                .child(
                    field(ui.text_size, "13")
                        .w(px(56.0))
                        .test_id("measure-text-size"),
                )
                .child(t("points").text_color(gp().muted)),
        ))
        .child(view().child(dynamic(move || {
            let drawn = as_drawn(ui, |now, then| now.text_size == then.text_size)?;
            (!drawn.size.is_empty()).then(|| line(drawn.size, gp().muted))
        })))
        .child(option_row("Title", field(ui.title, "").w(px(200.0))))
        .child(option_row("Caption", caption));
    view()
        .flex_row()
        .flex_wrap()
        .items_start()
        .gap(px(look::GAP_12))
        .child(left)
        .child(right)
}

/// What R says of the figure where it isn't as its options ask, while the
/// options are the `same` as those it was drawn with: not beside a number just
/// typed, which no figure has been drawn with yet.
fn as_drawn(
    ui: MeasureUi,
    same: impl Fn(&GroupFigureOptions, &GroupFigureOptions) -> bool,
) -> Option<FigureAsDrawn> {
    let now = draft(ui)?.options;
    ui.outcome.with(|o| {
        let o = o.as_ref().filter(|o| same(&now, &o.spec.options))?;
        o.result.drawn.clone()
    })
}

/// The names the figure shows for the groups: a field for each, its
/// swatch beside it, empty for the table's own name. Made again when
/// Options… opens or is reset; the table, the test and the words keep
/// the table's names.
fn names(d: &Rc<PageData>, a: &Actions, ui: MeasureUi) -> Option<View> {
    ui.names_made.get();
    let (groups, now) = untracked(|| {
        let groups = ui.grid.with(|g| spec::group_names(&d.facts, g));
        (groups, draft(ui).map(|d| d.options))
    });
    let now = now?;
    // The colours as the options have them now: the squares follow, and the
    // fields stay as they are.
    let sd = d.clone();
    let shown = computed(move || {
        draft(ui).map(|now| {
            ui.grid
                .with(|g| colours::shown(&sd.facts_with(&now.options), g))
        })
    });
    let mut col = column().gap(px(look::GAP_4));
    for (i, g) in groups.iter().enumerate() {
        let text = signal(now.names.get(g).cloned().unwrap_or_default());
        let (group, fa) = (g.clone(), a.clone());
        effect(move || {
            let typed = text.get().trim().to_string();
            let name = (!typed.is_empty() && typed != group).then_some(typed);
            if draft(ui).is_some_and(|d| d.options.names.get(&group) != name.as_ref()) {
                untracked(|| {
                    change(ui, &fa, |o| match &name {
                        Some(n) => {
                            o.names.insert(group.clone(), n.clone());
                        }
                        None => {
                            o.names.remove(&group);
                        }
                    })
                });
            }
        });
        let (group, sd) = (g.clone(), d.clone());
        let square = view().flex_none().child(dynamic(move || {
            shown.with(|shown| {
                let colour = group_colour(&sd.facts, shown.as_ref()?, &group, i);
                Some(swatch(colour).test_id(&format!("measure-name-colour-{i}")))
            })
        }));
        col = col.child(option_row(
            if i == 0 { "Names" } else { "" },
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_6))
                .child(square)
                .child(
                    field(text, g)
                        .w(px(180.0))
                        .test_id(&format!("measure-name-{i}")),
                ),
        ));
    }
    Some(col)
}

/// The axis's name when none is typed: the values' name and unit.
fn axis_placeholder(facts: &sandhill_proto::MeasureFacts) -> String {
    let name = facts
        .values_name
        .as_ref()
        .map_or("Value".to_string(), |v| v.value.clone());
    match facts.unit.as_deref().filter(|u| !u.is_empty()) {
        Some(unit) => format!("{name} ({unit})"),
        None => name,
    }
}

impl PageData {
    /// The facts with these options, for the swatches.
    fn facts_with(&self, options: &GroupFigureOptions) -> sandhill_proto::MeasureFacts {
        let mut facts = self.facts.clone();
        facts.options = options.clone();
        facts
    }
}

/// The buttons: Reset to Sandhill's, the note, Preview, Cancel and Keep.
fn foot(a: &Actions, ui: MeasureUi) -> View {
    let p = gp();
    let (reset, preview, cancel, keep) = (a.clone(), a.clone(), a.clone(), a.clone());
    options_dialog::foot(
        Some(options_dialog::Button::new(
            "Reset to Sandhill’s",
            true,
            "measure-options-reset",
            move || {
                ui.axis_name.set(String::new());
                ui.title.set(String::new());
                ui.text_size.set("13".into());
                ui.axis_from.set(String::new());
                ui.axis_to.set(String::new());
                change(ui, &reset, |o| *o = GroupFigureOptions::default());
                ui.names_made.update(|n| *n += 1);
            },
        )),
        Some(
            line("The table and the test are not touched.", p.muted)
                .number_of_lines(1)
                .into_element(),
        ),
        options_dialog::Button::new("Preview", true, "measure-options-preview", move || {
            self::preview(&preview, ui)
        }),
        options_dialog::Button::new("Cancel", true, "measure-options-cancel", move || {
            close(&cancel, ui, false)
        }),
        options_dialog::Button::new("Keep", true, "measure-options-keep", move || {
            close(&keep, ui, true)
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_end_that_the_figure_has_no_use_for_is_named() {
        for (kind, scale, from, to, said) in [
            ("dots", "even", Some(40.0), Some(-1.0), ""),
            (
                "bars",
                "even",
                Some(40.0),
                Some(200.0),
                "Columns start at 0: 40 is not used.",
            ),
            // The higher of two is the axis's top, whichever field holds it.
            (
                "bars",
                "even",
                Some(200.0),
                Some(40.0),
                "Columns start at 0: 40 is not used.",
            ),
            (
                "bars",
                "even",
                None,
                Some(-0.5),
                "Columns start at 0: −0.5 is not used.",
            ),
            (
                "bars",
                "even",
                Some(-10.0),
                Some(-5.0),
                "Columns start at 0: −5 is not used.",
            ),
            ("bars", "even", Some(-10.0), Some(5.0), ""),
            ("bars", "even", Some(0.0), None, ""),
            ("bars", "tenfold", Some(40.0), None, ""),
            (
                "dots",
                "doubling",
                Some(0.0),
                Some(9.0),
                "This axis has no 0 or less: 0 is not used.",
            ),
            (
                "box",
                "tenfold",
                Some(-2.0),
                Some(0.0),
                "This axis has no 0 or less: −2 and 0 are not used.",
            ),
        ] {
            let o = GroupFigureOptions {
                kind: kind.into(),
                axis_from: from,
                axis_to: to,
                ..Default::default()
            };
            assert_eq!(
                ends_not_used(&o, scale).unwrap_or_default(),
                said,
                "{kind}, {scale}, {from:?} to {to:?}"
            );
        }
    }
}
