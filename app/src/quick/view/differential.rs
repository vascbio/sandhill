//! Find Changed Genes' form (`docs/design/find-changed-genes-plan.md`):
//! the method, the question (a ready-made design, chosen pairs, or one's
//! own formula), batch handling, and Run. As the Guide shows it since
//! 2026-12-15 (part 3, option C, F1–F7): the choices short, the designs as
//! one list of names made from the factors, Batch handling a menu, and
//! what the chosen ones mean apart from them (`DeForm::help`), which the
//! Guide puts in its right column and Explore a Table under the choices.

use nsh_core::prelude::*;
use sandhill_proto::{GuidedKind, Known, QuickCardTable, QuickDeMethod, QuickFactor};

use super::{GUIDE_FORM_FIELD, GUIDE_NUMBER_FIELD, field, gp, heading, line, small_button};
use crate::icons::icon;
use crate::look;
use crate::quick::differential::{self as de, DeForm};
use crate::quick::{Item, Quick, factors, placeholder};
use crate::welcome::widgets::{self, Kind};
use crate::workbench::Workbench;

thread_local! {
    /// Where the open comparison menu is, while one is open.
    static EFFECT_MENU: Signal<Option<Point<Points>>> =
        nsh_core::element::create_root(|| signal(None)).1;
    /// Where the open Batch handling menu is, while it is open.
    static BATCH_MENU: Signal<Option<Point<Points>>> =
        nsh_core::element::create_root(|| signal(None)).1;
}

fn effect_menu() -> Signal<Option<Point<Points>>> {
    EFFECT_MENU.with(|m| *m)
}

fn batch_menu() -> Signal<Option<Point<Points>>> {
    BATCH_MENU.with(|m| *m)
}

/// A muted line, within the reading width (Q1335: no line runs across
/// the whole step).
fn note(s: impl Into<String>) -> Text {
    line(s, gp().muted).max_w(|| px(look::reading_measure()))
}

/// One choice among several as buttons, the chosen one primary
/// (`update`); a press changes the session with `set`.
fn update<T: Clone + 'static>(
    wb: &Workbench,
    items: impl IntoIterator<Item = (String, bool, T)>,
    set: fn(&mut Quick, T),
) -> View {
    let mut row = view().flex_row().flex_wrap().gap(px(look::GAP_4));
    for (label, selected, value) in items {
        let wb = wb.clone();
        row = row.child(small_button(
            &label,
            if selected { Kind::Primary } else { Kind::Plain },
            true,
            move || {
                let value = value.clone();
                wb.update_quick(|q| set(q, value));
            },
        ));
    }
    row
}

/// A row of the form: its muted label, then what is chosen there.
fn labelled(label: &str, choice: View) -> View {
    let p = gp();
    view()
        .test_id(&format!("de-{}", label.to_lowercase().replace(' ', "-")))
        .flex_row()
        .items_center()
        .gap(px(look::GAP_6))
        .child(
            text(label.to_string())
                .w(px(FORM_LABEL))
                .flex_none()
                .text_size(move || px(look::small()))
                .text_color(p.muted),
        )
        .child(view().flex_1().min_w(px(0.0)).child(choice))
}

/// The width of a row's label ("Compare", "Within each").
const FORM_LABEL: f32 = 76.0;

/// One part of the help: a bold name and its lines.
pub(super) fn help_part(title: impl Into<String>, lines: Vec<Text>) -> View {
    view()
        .gap(px(look::GAP_2))
        .min_w(px(0.0))
        .child(
            text(title.into())
                .text_size(move || px(look::small()))
                .font_weight(FontWeight::SEMIBOLD),
        )
        .children(lines)
}

/// A line of the help, wrapping in its column.
pub(super) fn help_line(s: impl Into<String>) -> Text {
    line(s, gp().muted)
}

/// A ready-made design in the list: a round mark and its name, greyed and
/// inert when it can't run with these samples (e19253c5's check).
fn design_row(label: &str, on: bool, usable: bool, pick: impl Fn() + 'static) -> View {
    let p = gp();
    let mark = view()
        .size(move || px(look::icon()))
        .flex_shrink_0()
        .rounded_full()
        .border_1()
        .border_color(if on { p.accent } else { p.ink(40.0) })
        .items_center()
        .justify_center()
        .child(on.then(|| view().size(px(6.0)).rounded_full().bg(p.accent)));
    let row = view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_6))
        .px(px(look::GAP_4))
        .min_h(move || px(look::control_row()))
        .rounded(px(look::CONTROL_RADIUS))
        .role(AccessibilityRole::Radio)
        .label(label.to_string())
        .accessibility_state(AccessibilityState {
            checked: Some(if on {
                nsh_core::Checked::True
            } else {
                nsh_core::Checked::False
            }),
            disabled: !usable,
            ..Default::default()
        })
        .test_id("de-design")
        .child(mark)
        .child(
            text(label.to_string())
                .text_size(move || px(look::small()))
                .text_color(if usable { p.text } else { p.faint })
                .min_w(px(0.0)),
        );
    if usable {
        row.hover(move |s| s.bg(p.ink(look::ROW_HOVER)))
            .on_press(pick)
    } else {
        row.opacity(0.6)
    }
}

/// The form's two parts: its choices, and what the chosen ones mean.
pub struct DeView {
    pub choices: View,
    pub help: Option<View>,
}

impl DeView {
    fn only(choices: View) -> Self {
        Self {
            choices,
            help: None,
        }
    }
}

/// Explore a Table's form: the help under the choices (no right column
/// there).
pub fn find_changed_genes_below(wb: &Workbench, q: &Quick, table: &QuickCardTable) -> View {
    let form = find_changed_genes(wb, q, table);
    form.choices
        .children(form.help.map(|help| help.pt(px(look::GAP_8))))
}

pub fn find_changed_genes(wb: &Workbench, q: &Quick, table: &QuickCardTable) -> DeView {
    let form = &q.de;
    let mut body = view().items_start().gap(px(look::GAP_6));
    let mut help = view().gap(px(look::GAP_12)).min_w(px(0.0));
    // Explore a Table opens the form with Set Up a Comparison…; a Guide
    // shows it before a run and after Change… (Juanjose, 2026-12-15, F1).
    if q.analysis.is_none() && !q.show_differential {
        let open = wb.clone();
        return DeView::only(body.child(small_button(
            "Set Up a Comparison…",
            Kind::Plain,
            true,
            move || open.update_quick(|q| q.show_differential = true),
        )));
    }
    if q.analysis.is_none() {
        let hide = wb.clone();
        body = body.child(small_button("Hide Setup", Kind::Plain, true, move || {
            hide.update_quick(|q| q.show_differential = false)
        }));
    }
    let choices = form.choices(&q.card, table);
    let (first, second) = form.chosen(&choices);
    let Some(first) = first else {
        let where_to = if q.analysis.is_some() {
            "Your samples"
        } else {
            "What we know"
        };
        let edit = wb.clone();
        return DeView::only(
            body.child(note(format!(
                "Add a sample factor with at least two levels in {where_to}. You can type levels or import a sample sheet."
            )))
            .child(small_button("Edit Sample Factors", Kind::Plain, true, move || {
                // A guided analysis opens its Your samples step.
                if edit.with_quick_untracked(|q| q.analysis.is_some()) == Some(true) {
                    edit.guided_open(sandhill_proto::GuidedStepId::Samples);
                } else {
                    edit.update_quick(|q| q.open = Some(Item::Groups))
                }
            })),
        );
    };
    let busy = q.busy.is_some() || q.loaded_in.is_none();
    let batch_factor = form.batch_factor(&choices, Some(first), second);
    let left_out = crate::quick::guided::left_out(q);
    let samples = crate::quick::usable(&table.samples)
        .unwrap_or_default()
        .into_iter()
        .filter(|sample| !left_out.contains(sample))
        .collect::<Vec<_>>();
    let batch = form.batch.request(batch_factor).unwrap_or_default();
    // The method and its one tick on one row.
    let mut method = view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(look::GAP_8))
        .child(update(
            wb,
            [
                QuickDeMethod::Deseq2,
                QuickDeMethod::Edger,
                QuickDeMethod::Limma,
            ]
            .into_iter()
            .map(|m| (m.label().into(), form.method == m, m)),
            |q, m| q.de.method = m,
        ));
    match form.method {
        QuickDeMethod::Deseq2 => {
            let wb = wb.clone();
            method = method.child(widgets::checkbox(
                form.shrink,
                "Shrink fold changes with apeglm",
                move |yes| wb.update_quick(|q| q.de.shrink = yes),
            ));
        }
        QuickDeMethod::Limma => {
            let wb = wb.clone();
            method = method.child(widgets::checkbox(
                form.quality_weights,
                "Estimate sample quality weights",
                move |yes| wb.update_quick(|q| q.de.quality_weights = yes),
            ));
        }
        QuickDeMethod::Edger => {}
    }
    body = body.child(heading("Method")).child(method);
    if q.analysis
        .as_ref()
        .is_some_and(|a| a.kind == GuidedKind::BulkRnaseq)
        && let Some(inputs) = q.inputs
    {
        let change = wb.clone();
        let custom = form.custom_low_expression;
        body = body.child(heading("Low-expression filter")).child(
            widgets::checkbox(custom, "Use a minimum read count", move |yes| {
                change.update_quick(|q| q.de.custom_low_expression = yes);
            })
            .test_id("de-low-expression"),
        );
        if custom {
            let number = |value: Signal<String>, placeholder: &str, id: &str| {
                let wb = wb.clone();
                field(value, placeholder)
                    .w(px(GUIDE_NUMBER_FIELD))
                    .on_change(move |text: &str| {
                        value.set(text.to_string());
                        wb.update_quick(|_| {});
                    })
                    .test_id(id)
            };
            body = body.child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(px(look::GAP_4))
                    .child(line("Keep genes with at least", gp().text))
                    .child(number(inputs.filter_min_count, "Count", "de-filter-count"))
                    .child(line("reads in at least", gp().text))
                    .child(number(
                        inputs.filter_min_samples,
                        "Samples",
                        "de-filter-samples",
                    ))
                    .child(line("samples", gp().text)),
            );
        }
        let reason = if custom {
            "Only genes that meet the count in enough included samples go into the test. Run again after changing either number to fit the model with those genes."
        } else if form.method == QuickDeMethod::Deseq2 {
            "DESeq2 keeps all genes before fitting. It uses its usual filter on average expression when adjusting p-values."
        } else {
            "The method drops genes with too few reads for this design before fitting."
        };
        help = help.child(help_part(
            "Which genes are tested?",
            vec![help_line(reason)],
        ));
    }
    if q.analysis
        .as_ref()
        .is_some_and(crate::quick::guided::atac_steps::is_atac)
    {
        // ATAC-seq: the whole libraries by default, as DiffBind does; the
        // counts in the regions for a study expected to change little.
        // CUT&RUN and CUT&Tag with E. coli DNA named: the spike-in first and
        // chosen (Q1218); without a spike-in, what own size can hide (Q1219).
        use crate::quick::guided::atac_steps;
        use sandhill_proto::QuickNormalise;
        let analysis = q.analysis.as_ref();
        let spike = analysis.is_some_and(atac_steps::spike_in);
        let cut = analysis.is_some_and(atac_steps::cut);
        let chosen = analysis.map_or(QuickNormalise::Library, |analysis| {
            atac_steps::normalise(form.normalise, analysis)
        });
        let mut pills = Vec::new();
        if spike {
            pills.push((
                "E. coli spike-in".to_string(),
                chosen == QuickNormalise::Spike,
                Some(QuickNormalise::Spike),
            ));
        }
        pills.push((
            "Usable fragments".to_string(),
            chosen == QuickNormalise::Library,
            Some(QuickNormalise::Library),
        ));
        pills.push((
            "Reads in regions".to_string(),
            chosen == QuickNormalise::Regions,
            Some(QuickNormalise::Regions),
        ));
        let lines: Vec<&str> = if spike {
            vec![
                "E. coli spike-in: each sample’s E. coli read pairs, as DiffBind does with a spike-in, because E. coli DNA was named in Your reads. It shows a change across the whole genome.",
                "If Read quality warned that a sample has too few, choose Usable fragments here, or Find the Peaks Again by Sample Size.",
            ]
        } else if cut {
            vec![
                "Usable fragments: each sample’s whole library, DiffBind’s default. Reads in regions: DESeq2’s own way, for a study where only a few regions should change. If the MA plot’s cloud sits off zero, try the other.",
                "No spike-in was named in Your reads, so samples are compared by their own size: a change across the whole genome, such as a mark lost everywhere after a drug, doesn’t show.",
            ]
        } else {
            vec![
                "Usable fragments: each sample’s whole library, DiffBind’s default. Reads in regions: DESeq2’s own way, for a study where only a few regions should change. If the MA plot’s cloud sits off zero, try the other.",
            ]
        };
        body = body
            .child(heading("Normalise by"))
            .child(update(wb, pills, |q, normalise| q.de.normalise = normalise));
        help = help.child(help_part(
            "Normalise by",
            lines
                .into_iter()
                .map(|said| help_line(said).test_id("de-normalise-line"))
                .collect(),
        ));
    }
    body = body
        .child(heading("What do you want to find?"))
        .child(update(
            wb,
            [
                ("Ready-made design".into(), !form.own, false),
                ("Write my own formula".into(), form.own, true),
            ],
            |q, own| {
                q.de.own = own;
                q.de.effect = None;
            },
        ));
    let wald = help_part(
        "Wald or LRT?",
        vec![help_line(
            "A Wald test compares two things and gives their fold change. An LRT asks if several terms matter together. Its p-value answers that wider question; you pick the comparison for the fold change. edgeR and limma use F-tests for the wider question.",
        )],
    );

    let can_run;
    if form.own {
        let formula = wb.quick_input(|i| i.formula);
        let reduced = wb.quick_input(|i| i.reduced);
        let problem = form.selected_problem(&q.card, table, &formula, &reduced, &samples);
        help = help.child(help_part(
            "Your formula",
            vec![help_line(format!(
                "Use the sample factors: {}. Sandhill checks it before it runs and says what is wrong in plain words.",
                factors(&q.card)
                    .iter()
                    .map(|f| de::r_term(&f.name))
                    .collect::<Vec<_>>()
                    .join(", ")
            ))],
        ));
        if let Some(inputs) = q.inputs {
            body = body.child(labelled(
                "Formula",
                formula_field(wb, inputs.formula, placeholder::FORMULA),
            ));
        }
        body = body.child(labelled(
            "Test",
            update(
                wb,
                [
                    (
                        de::test_label(form.method, false).into(),
                        !form.own_lrt,
                        false,
                    ),
                    (
                        de::test_label(form.method, true).to_string() + " (full vs reduced)",
                        form.own_lrt,
                        true,
                    ),
                ],
                |q, yes| q.de.own_lrt = yes,
            ),
        ));
        if form.own_lrt {
            body = body.child(note(
                "Reduced formula: leave out the terms you want to test.",
            ));
            if let Some(inputs) = q.inputs {
                body = body.child(labelled(
                    "Reduced",
                    formula_field(wb, inputs.reduced, placeholder::REDUCED),
                ));
            }
        }
        if form.batch.named()
            && matches!(form.batch, de::BatchChoice::Model | de::BatchChoice::Pairs)
            && !formula.trim().is_empty()
        {
            body = body.child(note(format!(
                "With batch: {}",
                de::batch_formula(&formula, form.batch, batch_factor)
            )));
        }
        body = body
            .child(heading(if form.own_lrt {
                "Fold change to show"
            } else {
                "Contrast to test"
            }))
            .child(update(
                wb,
                [
                    ("Two levels".into(), !form.by_coefficient, false),
                    ("One coefficient".into(), form.by_coefficient, true),
                ],
                |q, coefficient| {
                    q.de.by_coefficient = coefficient;
                    q.de.effect = None;
                },
            ));
        let effects = if form.by_coefficient {
            let request = form.coefficients_request(&q.card, table, &formula, batch_factor);
            let effects: Vec<_> = form
                .coefficients_for(&request)
                .iter()
                .map(|name| de::Effect::coefficient(name))
                .collect();
            let ready =
                !busy && !formula.trim().is_empty() && request.is_some() && problem.is_none();
            let wb = wb.clone();
            body = body.child(small_button(
                "List Coefficients from R",
                Kind::Plain,
                ready,
                move || {
                    if let Some(request) = request.clone() {
                        wb.quick_run_analysis(request);
                    }
                },
            ));
            effects
        } else {
            body = body.child(factor_choice(wb, &choices, first));
            de::all_pairs(first)
        };
        can_run = !effects.is_empty()
            && !formula.trim().is_empty()
            && (!form.own_lrt || !reduced.trim().is_empty())
            && problem.is_none();
        body = body.child(effects_menu(wb, form, effects));
        if let Some(problem) = problem {
            body = body.child(design_note(problem));
        }
    } else {
        // "Compare" and "Within each": what the designs are named from
        // (F4), whatever the factors are called.
        body = body.child(labelled("Compare", factor_choice(wb, &choices, first)));
        if choices.len() > 1 {
            body = body.child(labelled(
                "Within each",
                update(
                    wb,
                    std::iter::once(("None".into(), second.is_none(), None)).chain(
                        choices.iter().filter(|f| f.name != first.name).map(|f| {
                            (
                                f.name.clone(),
                                second.is_some_and(|s| s.name == f.name),
                                Some(f.name.clone()),
                            )
                        }),
                    ),
                    |q, name| {
                        q.de.second = name;
                        q.de.question = None;
                        q.de.effect = None;
                    },
                ),
            ));
        }
        let designs = de::ready_designs(first, second, &q.card);
        let chosen = form.ready(&designs);
        let problems: Vec<_> = designs
            .iter()
            .map(|design| form.ready_problem(design, &q.card, table, &samples, &batch))
            .collect();
        // Each different reason once, above the designs it greys (F6).
        let mut reasons: Vec<&String> = Vec::new();
        for problem in problems.iter().flatten() {
            if !reasons.contains(&problem) {
                reasons.push(problem);
            }
        }
        for reason in reasons {
            body = body.child(
                view()
                    .flex_row()
                    .items_start()
                    .gap(px(look::GAP_6))
                    .max_w(|| px(look::reading_measure()))
                    .test_id("de-design-reason")
                    .child(icon("warning", look::icon_small, gp().warn))
                    .child(note(reason.clone()).flex_1().min_w(px(0.0))),
            );
        }
        let mut list = view().gap(px(look::GAP_2)).test_id("de-designs");
        let mut chosen_available = false;
        for (design, problem) in designs.iter().zip(&problems) {
            let selected = chosen.is_some_and(|d| d.question == design.question);
            if selected {
                chosen_available = problem.is_none();
            }
            let question = design.question;
            let wb = wb.clone();
            list = list.child(design_row(
                &design.title,
                selected && problem.is_none(),
                problem.is_none(),
                move || {
                    wb.update_quick(|q| {
                        q.de.question = Some(question);
                        q.de.effect = None;
                    })
                },
            ));
        }
        body = body.child(list);
        if let Some(design) = chosen.filter(|_| chosen_available) {
            // F3: the chosen design's formula, test and when to use it,
            // apart from the list.
            let formula = de::batch_formula(&design.formula, form.batch, batch_factor);
            let reduced = design
                .reduced
                .as_ref()
                .map(|r| format!("against {}", de::batch_formula(r, form.batch, batch_factor)));
            let combined = design
                .combined
                .as_ref()
                .map(|g| format!("{} joins {} and {}", g.name, g.first, g.second));
            let tables = match design.effect_choice {
                de::EffectChoice::All => Some(format!(
                    "{} results {}, one per comparison.",
                    design.effects.len(),
                    if design.effects.len() == 1 {
                        "table"
                    } else {
                        "tables"
                    }
                )),
                _ => None,
            };
            help = help.child(
                help_part(
                    "The design",
                    [
                        Some(help_line(design.title.clone()).text_color(gp().text)),
                        Some(help_line(formula)),
                        reduced.map(help_line),
                        combined.map(help_line),
                        Some(help_line(de::test_label(
                            form.method,
                            design.reduced.is_some(),
                        ))),
                        Some(help_line(design.note.clone())),
                        tables.map(help_line),
                    ]
                    .into_iter()
                    .flatten()
                    .collect(),
                )
                .test_id("de-design-help"),
            );
        }
        can_run = chosen_available
            && chosen.is_some_and(|d| match d.effect_choice {
                de::EffectChoice::Pairs => d
                    .effects
                    .iter()
                    .enumerate()
                    .any(|(index, effect)| form.pair_checked(effect, index)),
                _ => !d.effects.is_empty(),
            });
        if let Some(chosen) = chosen.filter(|_| chosen_available) {
            match chosen.effect_choice {
                de::EffectChoice::Pairs => {
                    body = body.child(heading("Comparisons to test")).child(pairs(
                        wb,
                        form,
                        &chosen.effects,
                    ));
                    if !can_run {
                        body = body.child(note("Tick at least one pair to run."));
                    }
                }
                de::EffectChoice::One => {
                    body = body
                        .child(heading(if chosen.reduced.is_some() {
                            "Fold change to show"
                        } else {
                            "Comparison to test"
                        }))
                        .child(effects_menu(wb, form, chosen.effects.clone()));
                }
                de::EffectChoice::All => {}
            }
        }
    }
    help = help.child(wald);

    // Batch handling as a menu (F5): the chosen one, its line in the help.
    let (chosen_batch, batch_line) = form.batch.labels();
    body = body
        .child(heading("Batch handling"))
        .child(batch_choice(wb, form.batch));
    help = help.child(help_part(
        format!("Batch handling: {chosen_batch}"),
        vec![help_line(batch_line)],
    ));
    if form.batch.named() {
        body = body.child(note(if form.batch == de::BatchChoice::Pairs {
            "Which factor identifies pairs or donors?"
        } else {
            "Which factor identifies the batches?"
        }));
        let candidates = choices.iter().copied().filter(|f| {
            form.own || (f.name != first.name && !second.is_some_and(|s| s.name == f.name))
        });
        body = body.child(update(
            wb,
            candidates.map(|f| {
                (
                    f.name.clone(),
                    batch_factor == Some(&f.name),
                    Some(f.name.clone()),
                )
            }),
            |q, factor| {
                q.de.batch_factor = factor;
                q.de.effect = None;
            },
        ));
        if batch_factor.is_none() {
            body = body.child(note(
                "Add a separate factor for batches or pairs in What we know.",
            ));
        }
    }
    let has_gene = table.gene.as_ref().and_then(Known::usable).is_some();
    if !has_gene {
        body = body.child(note("Choose the gene identifier column in What we know."));
    }
    if q.analysis.is_none() {
        let run = wb.clone();
        body = body.child(small_button(
            "Find Changed Genes",
            Kind::Primary,
            !busy && can_run && has_gene && !(form.batch.named() && batch_factor.is_none()),
            move || run.quick_analyze(),
        ));
    }
    DeView {
        choices: body,
        help: Some(help),
    }
}

/// Batch handling's menu button: the chosen choice, the seven in its menu.
fn batch_choice(wb: &Workbench, chosen: de::BatchChoice) -> View {
    let menu = batch_menu();
    let button = widgets::button(
        chosen.labels().0,
        Some("chevron.down"),
        Kind::Plain,
        widgets::Size::Row,
    )
    .test_id("de-batch")
    .on_press(move |ev: &PressEvent| menu.set(Some(ev.page_position)));
    let wb = wb.clone();
    view().child(button).child(dynamic(move || {
        let at = menu.get()?;
        let items = de::BatchChoice::ALL
            .into_iter()
            .enumerate()
            .map(|(index, batch)| {
                let wb = wb.clone();
                menu_row(batch.labels().0, move || {
                    wb.update_quick(|q| {
                        q.de.batch = batch;
                        q.de.effect = None;
                    });
                    menu.set(None);
                })
                .test_id(&format!("de-batch-choice-{index}"))
            })
            .collect();
        Some(widgets::popup_menu(at, items, move || menu.set(None)))
    }))
}

fn design_note(text: String) -> View {
    view().child(note(text).max_w(|| px(look::reading_measure())))
}

/// A formula field; the form redraws as it is typed, so Run wakes.
fn formula_field(wb: &Workbench, value: Signal<String>, placeholder: &str) -> View {
    let wb = wb.clone();
    view()
        .w(px(GUIDE_FORM_FIELD))
        .max_w(relative(1.0))
        .child(field(value, placeholder).on_change(move |t: &str| {
            value.set(t.to_string());
            // The form reads the field when it draws: draw it again.
            wb.update_quick(|_| {});
        }))
}

fn factor_choice(wb: &Workbench, choices: &[&QuickFactor], first: &QuickFactor) -> View {
    update(
        wb,
        choices.iter().map(|f| {
            let selected = f.name == first.name;
            (f.name.clone(), selected, (f.name.clone(), selected))
        }),
        |q, (name, selected)| {
            q.de.first = Some(name);
            if !selected {
                q.de.reset_pairs();
            }
            q.de.effect = None;
        },
    )
}

/// Chosen pairs, one tick each (Juanjose, 2026-12-15, part 3): the pair
/// as its direction reads ("treated vs control"), Swap turning it round.
/// A pair ticked both ways says so and keeps both until it is unticked.
fn pairs(wb: &Workbench, form: &DeForm, effects: &[de::Effect]) -> View {
    let mut list = view().gap(px(look::GAP_2)).test_id("de-pairs");
    let mut done: Vec<usize> = Vec::new();
    for (index, effect) in effects.iter().enumerate() {
        if done.contains(&index) {
            continue;
        }
        // The same two levels the other way round.
        let back = effects.iter().position(|e| {
            e.comparison.higher == effect.comparison.lower
                && e.comparison.lower == effect.comparison.higher
        });
        done.extend(back);
        let forward_on = form.pair_checked(effect, index);
        let back_on = back.is_some_and(|b| form.pair_checked(&effects[b], b));
        let (shown, other) = match back {
            Some(b) if back_on && !forward_on => (b, Some(index)),
            _ => (index, back),
        };
        let label = match back {
            Some(b) if forward_on && back_on => {
                format!("{} and {}", effect.label(), effects[b].label())
            }
            _ => effects[shown].label(),
        };
        let shown_contrast = effects[shown].contrast.clone();
        let other_contrast = other.map(|o| effects[o].contrast.clone());
        let (tick_wb, tick_shown, tick_other) =
            (wb.clone(), shown_contrast.clone(), other_contrast.clone());
        let tick = widgets::checkbox(forward_on || back_on, &label, move |checked| {
            tick_wb.update_quick(|q| {
                let card = q.card.clone();
                q.de.set_pair(&card, &tick_shown, checked);
                if !checked && let Some(other) = &tick_other {
                    q.de.set_pair(&card, other, false);
                }
            })
        });
        let mut row = view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_8))
            .child(tick);
        if let Some(other) = other_contrast.filter(|_| forward_on != back_on) {
            let wb = wb.clone();
            row = row.child(
                small_button("Swap", Kind::Plain, true, move || {
                    let (shown, other) = (shown_contrast.clone(), other.clone());
                    wb.update_quick(|q| {
                        let card = q.card.clone();
                        q.de.set_pair(&card, &shown, false);
                        q.de.set_pair(&card, &other, true);
                    })
                })
                .test_id("de-pair-swap"),
            );
        }
        list = list.child(row);
    }
    list
}

/// The comparison picked, as a button opening the others (`de_effects`).
fn effects_menu(wb: &Workbench, form: &DeForm, effects: Vec<de::Effect>) -> View {
    let Some(selected) = form.pick(&effects) else {
        return view();
    };
    let menu = effect_menu();
    let button = widgets::button(
        &selected.label(),
        Some("chevron.down"),
        Kind::Plain,
        widgets::Size::Row,
    )
    .on_press(move |ev: &PressEvent| menu.set(Some(ev.page_position)));
    let wb = wb.clone();
    view().child(button).child(dynamic(move || {
        let at = menu.get()?;
        let items = effects
            .iter()
            .map(|effect| {
                let (wb, contrast) = (wb.clone(), effect.contrast.clone());
                menu_row(&effect.label(), move || {
                    let contrast = contrast.clone();
                    wb.update_quick(|q| q.de.effect = Some(contrast));
                    menu.set(None);
                })
            })
            .collect();
        Some(widgets::popup_menu(at, items, move || menu.set(None)))
    }))
}

/// A plain row of the comparison menu.
pub(super) fn menu_row(label: &str, act: impl Fn() + 'static) -> View {
    let p = gp();
    view()
        .flex_row()
        .items_center()
        .min_h(move || px(look::menu_row_h()))
        .px(px(look::GAP_6))
        .rounded(px(look::CONTROL_RADIUS))
        .hover(move |s| s.bg(p.ink(look::MENU_TINT)))
        .on_press(act)
        .child(line(label.to_string(), p.text).text_size(move || px(look::label())))
}
