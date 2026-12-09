//! Script and Methods… (`p1-methods`, section 5), in the result's place:
//! the methods paragraph written from what ran, with Copy, and the script
//! that runs it again outside Sandhill, with Copy and Save to Project.

use std::rc::Rc;

use nsh_core::prelude::*;

use super::{Actions, PageData, note, title};
use crate::look;
use crate::quick::guided::reads::view::footer_bar;
use crate::quick::guided::view::{beside_notes, bold, column, t};
use crate::quick::measure::{MeasureUi, Outcome, Panel, spec, words};
use crate::quick::view::{gp, line, small_button};
use crate::welcome::widgets::Kind;

/// The script's file in the project.
pub fn script_file(outcome: &Outcome) -> String {
    format!("scripts/{}-compare.R", spec::stem(&outcome.spec.table))
}

/// The script for a result, dated today.
pub fn script(outcome: &Outcome) -> String {
    sandhill_daemon::quick::compare_script::compare_script(
        &outcome.spec,
        &spec::stem(&outcome.spec.table),
        &sandhill_daemon::quick::design::today(),
    )
}

fn boxed() -> View {
    let p = gp();
    view()
        .gap(px(look::GAP_6))
        .px(px(look::GAP_8))
        .py(px(look::GAP_8))
        .rounded(px(look::RADIUS))
        .border(px(look::HAIRLINE))
        .border_color(p.line)
        .max_w(px(820.0))
}

pub(super) fn body(d: &Rc<PageData>, a: &Actions, ui: MeasureUi) -> View {
    let head = column()
        .gap(px(look::GAP_4))
        .child(title("Script and methods · Compare groups"));
    let a = a.clone();
    let results = view().child(dynamic(move || {
        let p = gp();
        let outcome = ui.outcome.get()?;
        let methods = words::typographic(&outcome.result.methods);
        let script = script(&outcome);
        let (copy_methods, copy_script, save) = (a.copy.clone(), a.copy.clone(), a.save_script.clone());
        let methods_text = methods.clone();
        let script_text = script.clone();
        Some(
            column()
                .gap(px(look::GAP_8))
                .pt(px(look::GAP_6))
                .child(
                    boxed()
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(look::GAP_6))
                                .child(bold("Methods"))
                                .child(view().flex_1())
                                .child(
                                    small_button("Copy", Kind::Plain, true, move || {
                                        copy_methods(methods_text.clone())
                                    })
                                    .test_id("measure-copy-methods"),
                                ),
                        )
                        .child(
                            t(methods)
                                .text_size(move || px(look::reading()))
                                .test_id("measure-methods-text"),
                        )
                        .child(line(
                            "Written by Sandhill from what ran, never by an AI. It also goes to methods.txt on Export….",
                            p.muted,
                        )),
                )
                .child(
                    boxed()
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(look::GAP_6))
                                .child(bold("Script"))
                                .child(t(script_file(&outcome)).text_color(p.muted))
                                .child(view().flex_1())
                                .child(
                                    small_button("Copy", Kind::Plain, true, move || {
                                        copy_script(script_text.clone())
                                    })
                                    .test_id("measure-copy-script"),
                                )
                                .child(
                                    small_button("Save to Project", Kind::Plain, true, move || {
                                        save()
                                    })
                                    .test_id("measure-save-script"),
                                ),
                        )
                        .child(
                            view()
                                .px(px(look::GAP_8))
                                .py(px(look::GAP_6))
                                .rounded(px(look::CONTROL_RADIUS))
                                .bg(p.ink(look::ROW_HOVER))
                                .child(
                                    text(script)
                                        .font_family(look::mono_family())
                                        .text_size(move || px(look::code()))
                                        .test_id("measure-script-text"),
                                ),
                        )
                        .child(line(
                            "scripts/sandhill-stats.R is a copy of the code Sandhill ran, saved beside it, so the two cannot drift.",
                            p.muted,
                        )),
                ),
        )
    }));
    // Several measures cite the adjustment across them as well.
    let across = match d.facts.several.as_ref().map(|s| s.measures.len()) {
        Some(n) if n >= 10 => {
            " Benjamini Y, Hochberg Y (1995), Controlling the false discovery rate: a practical and powerful approach to multiple testing, Journal of the Royal Statistical Society B 57:289–300."
        }
        Some(_) => {
            " Holm S (1979), A simple sequentially rejective multiple test procedure, Scandinavian Journal of Statistics 6:65–70."
        }
        None => "",
    };
    let notes = column()
        .gap(px(look::GAP_8))
        .child(note(
            "What it needs",
            "R 4.6 or later. The tests use R alone; the figure needs ggplot2. It runs outside Sandhill and gives the same comparisons.tsv.",
        ))
        .child(note(
            "References",
            format!("R Core Team (2026), R: A Language and Environment for Statistical Computing. Dunnett CW (1955), A multiple comparison procedure for comparing several treatments with a control, Journal of the American Statistical Association 50:1096–1121.{across} Wickham H (2016), ggplot2. Each package’s own citation follows when it is used."),
        ));
    beside_notes(d.beside, head, results, notes)
}

pub(super) fn footer(ui: MeasureUi) -> View {
    let p = gp();
    let escape = ui;
    on_key("escape", move |_| escape.panel.set(Panel::None));
    let saved = ui.saved.get();
    footer_bar(
        Some(("step.done", p.ok)),
        saved.unwrap_or_else(|| "Nothing here changes the result.".into()),
        vec![
            small_button("Done", Kind::Primary, true, move || {
                ui.panel.set(Panel::None)
            })
            .test_id("measure-methods-done"),
        ],
    )
}
