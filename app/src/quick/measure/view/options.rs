//! Options… (`graph-options`), in the result's place as the Guides open
//! it (Q831): the figure, drawn again half a second after each change,
//! and its options (colours for every figure of the session, the kind,
//! the bar, the marks, the axis, the text). Keep, Cancel and Reset to
//! Sandhill's. The table and the test are not touched.

use std::collections::BTreeMap;
use std::rc::Rc;

use nsh_core::element::desktop::{MenuItem, popup_menu};
use nsh_core::prelude::*;
use sandhill_proto::{GroupFigureOptions, Known, NPG_GROUPS, OKABE_ITO_GROUPS, OneRowIs};

use super::{Actions, PageData, title};
use crate::guide::figures;
use crate::icons::icon;
use crate::look;
use crate::quick::guided::reads::view::footer_bar;
use crate::quick::guided::view::{bold, column, t};
use crate::quick::measure::spec::{self, Used};
use crate::quick::measure::{MeasureUi, OptionsDraft, Panel, words};
use crate::quick::view::{field, gp, line, pill, small_button};
use crate::welcome::widgets::{Kind, checkbox};

/// A choice: its words, whether it is picked, what it does.
type Choice = (String, bool, Rc<dyn Fn()>);

/// A label's width in the options' columns.
const LABEL: f32 = 96.0;

fn draft(ui: MeasureUi) -> Option<OptionsDraft> {
    ui.panel.with(|p| match p {
        Panel::Options(d) => Some((**d).clone()),
        _ => None,
    })
}

/// Changes the options and draws the figure again.
fn change(ui: MeasureUi, a: &Actions, f: impl Fn(&mut GroupFigureOptions)) {
    let mut now = None;
    ui.panel.update(|p| {
        if let Panel::Options(d) = p {
            f(&mut d.options);
            now = Some(d.options.clone());
        }
    });
    if let Some(options) = now {
        (a.redraw)(options);
    }
}

/// The groups' colours from a palette, by their order.
fn palette_colours(groups: &[String], palette: &[&str]) -> BTreeMap<String, String> {
    groups
        .iter()
        .enumerate()
        .map(|(i, g)| (g.clone(), palette[i % palette.len()].to_string()))
        .collect()
}

/// Which colours the options hold: Sandhill's, Colour-blind safe, or the
/// person's own.
fn scheme(options: &GroupFigureOptions, groups: &[String]) -> &'static str {
    if options.colours.is_empty() || options.colours == palette_colours(groups, &NPG_GROUPS) {
        "Sandhill’s"
    } else if options.colours == palette_colours(groups, &OKABE_ITO_GROUPS) {
        "Colour-blind safe"
    } else {
        "Your own"
    }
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

pub(super) fn body(d: &Rc<PageData>, a: &Actions, ui: MeasureUi) -> View {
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
    let label = spec::figure_label(&d.facts);
    let figure = column()
        .gap(px(look::GAP_6))
        .w(px(figures::FIGURE_MAX_WIDTH))
        .flex_none()
        .child(dynamic(move || {
            let frame = figures::frame().test_id("measure-options-figure");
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
    let (od, oa) = (d.clone(), a.clone());
    let controls = controls(&od, &oa, ui);
    column()
        .gap(px(look::GAP_8))
        .child(title(&format!("Graph options · {label}")))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_start()
                .gap(px(look::GAP_12))
                .child(figure)
                .child(controls),
        )
}

/// The options' left column, drawn again as the options change.
fn left_controls(d: &Rc<PageData>, a: &Actions, ui: MeasureUi) -> Option<View> {
    let draft = draft(ui)?;
    let o = draft.options.clone();
    let groups = ui.grid.with(|g| Used::of(&d.facts, g).names());
    let matched = d
        .facts
        .one_row_is
        .as_ref()
        .and_then(Known::usable)
        .is_some_and(|k| *k == OneRowIs::Experiment);
    let act = |f: Rc<dyn Fn(&mut GroupFigureOptions)>| -> Rc<dyn Fn()> {
        let a = a.clone();
        Rc::new(move || change(ui, &a, |o| f(o)))
    };
    // Colours, for every figure in this session.
    let (npg, okabe) = (
        palette_colours(&groups, &NPG_GROUPS),
        palette_colours(&groups, &OKABE_ITO_GROUPS),
    );
    let now = scheme(&o, &groups);
    let colours = dropdown(
        now,
        150.0,
        "measure-colours",
        vec![
            (
                "Sandhill’s".into(),
                now == "Sandhill’s",
                act(Rc::new(move |o| o.colours = npg.clone())),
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
    for (i, g) in groups.iter().enumerate() {
        let colour = super::grid::group_colour(&d.facts_with(&o), g, i);
        swatches = swatches
            .child(crate::quick::guided::images::view::swatch(colour))
            .child(t(g.clone()));
    }
    let pills = |choices: Vec<Choice>| {
        let mut row = view().flex_row().flex_wrap().gap(px(look::GAP_4));
        for (label, on, act) in choices {
            row = row.child(pill(&label, on, move || act()));
        }
        row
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
        .child(colours)
        .child(swatches)
        .child(group("Kind"))
        .child(pills(vec![
            ("Dots".into(), o.kind == "dots", kind("dots")),
            ("Bars".into(), o.kind == "bars", kind("bars")),
            ("Box".into(), o.kind == "box", kind("box")),
            ("Violin".into(), o.kind == "violin", kind("violin")),
        ]));
    if matched {
        let join = a.clone();
        left = left.child(checkbox(
            o.join,
            "Join each experiment’s dots",
            move |on| change(ui, &join, |o| o.join = on),
        ));
    }
    left = left
        .child(group("Middle and spread"))
        .child(option_row(
            "Bar shows",
            dropdown(
                bar_label,
                190.0,
                "measure-bar",
                vec![
                    ("95% interval of the mean".into(), o.bar == "ci", bar("ci")),
                    ("SD".into(), o.bar == "sd", bar("sd")),
                    ("SEM".into(), o.bar == "sem", bar("sem")),
                ],
            ),
        ))
        .child(group("Marks over the groups"))
        .child(pills(vec![
            ("p-values".into(), o.marks == "p", marks("p")),
            ("Stars".into(), o.marks == "stars", marks("stars")),
            ("None".into(), o.marks == "none", marks("none")),
        ]));
    Some(left)
}

/// The options: the left column and the axis's scale and the caption
/// drawn again as they change; the typed fields stay, so they keep the
/// keyboard while their text changes the options.
fn controls(d: &Rc<PageData>, a: &Actions, ui: MeasureUi) -> View {
    let (ld, la) = (d.clone(), a.clone());
    let left = view().child(dynamic(move || left_controls(&ld, &la, ui)));
    let (sd, sa) = (d.clone(), a.clone());
    let scale = view().child(dynamic(move || {
        let o = draft(ui)?.options;
        let ratios = sd.facts.compare_as == sandhill_proto::CompareAs::Ratios;
        let scale = o
            .axis
            .clone()
            .unwrap_or_else(|| if ratios { "doubling" } else { "even" }.into());
        let mut row = view().flex_row().flex_wrap().gap(px(look::GAP_4));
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
    let ca = a.clone();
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
        .child(option_row("Scale", scale))
        .child(option_row(
            "Name",
            field(ui.axis_name, &axis_placeholder(&d.facts))
                .w(px(200.0))
                .test_id("measure-axis-name"),
        ))
        .child(group("Text"))
        .child(option_row(
            "Size",
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_6))
                .child(field(ui.text_size, "13").w(px(56.0)))
                .child(t("points").text_color(gp().muted)),
        ))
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

pub(super) fn footer(a: &Actions, ui: MeasureUi) -> View {
    let p = gp();
    let (reset, cancel, keep) = (a.clone(), a.cancel_options.clone(), a.keep_options.clone());
    let escape = cancel.clone();
    on_key("escape", move |_| {
        if let Some(d) = draft(ui) {
            ui.panel.set(Panel::None);
            escape(d.before);
        }
    });
    footer_bar(
        Some(("step.done", p.ok)),
        "Drawn again as you change an option. The table and the test are not touched.".into(),
        vec![
            small_button("Reset to Sandhill’s", Kind::Plain, true, move || {
                ui.axis_name.set(String::new());
                ui.title.set(String::new());
                ui.text_size.set("13".into());
                change(ui, &reset, |o| *o = GroupFigureOptions::default());
            })
            .test_id("measure-options-reset"),
            small_button("Cancel", Kind::Plain, true, move || {
                if let Some(d) = draft(ui) {
                    ui.panel.set(Panel::None);
                    cancel(d.before);
                }
            })
            .test_id("measure-options-cancel"),
            small_button("Keep", Kind::Primary, true, move || {
                if let Some(d) = draft(ui) {
                    ui.panel.set(Panel::None);
                    keep(d.options);
                }
            })
            .test_id("measure-options-keep"),
        ],
    )
}
