//! Change… (`p1-choose`): what is compared and as what, the test
//! Sandhill suggests with why, the other tests that fit with when to use
//! each, and those that do not fit with why. Nothing changes until Use
//! This Test.

use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_proto::{CompareAs, CompareWith, Known, OneRowIs};

use super::{Actions, PageData, choice, note, prose, title, track};
use crate::look;
use crate::quick::guided::reads::view::footer_bar;
use crate::quick::guided::view::{beside_notes, bold, column, t};
use crate::quick::measure::spec::{self, Used};
use crate::quick::measure::{ChooseDraft, MeasureUi, Panel, words};
use crate::quick::view::{gp, line, pill, small_button};
use crate::welcome::widgets::{Kind, Tip as _, checkbox};

/// The draft in Change…, if it is open.
fn draft(ui: MeasureUi) -> Option<ChooseDraft> {
    ui.panel.with(|p| match p {
        Panel::Choose(d) => Some(d.clone()),
        _ => None,
    })
}

fn set(ui: MeasureUi, change: impl Fn(&mut ChooseDraft)) {
    ui.panel.update(|p| {
        if let Panel::Choose(d) = p {
            change(d);
        }
    });
}

pub(super) fn body(d: &Rc<PageData>, a: &Actions, ui: MeasureUi) -> View {
    if d.facts.two_way.is_some() {
        return super::two_way::choose_body(d, a, ui);
    }
    let head = column()
        .gap(px(look::GAP_4))
        .child(title("Compare groups: the test"))
        .child(prose(
            "Sandhill picks the test from what the table is. Change an answer and the suggestion follows; the other tests that fit are under it, each with when to use it.",
        ));
    let bd = d.clone();
    let results = view().child(dynamic(move || choices(&bd, ui)));
    let nd = d.clone();
    let notes = view().child(dynamic(move || {
        let compare = draft(ui)?.compare;
        let (k, control) = ui.grid.with(|g| {
            let names = spec::group_names(&nd.facts, g);
            (names.len(), spec::control(&nd.facts, &names).unwrap_or_default())
        });
        let one_row = nd
            .facts
            .one_row_is
            .as_ref()
            .and_then(Known::usable)
            .copied()
            .unwrap_or(OneRowIs::Sample);
        Some(column()
            .gap(px(look::GAP_8))
            .child(note(
                "How Sandhill chose",
                words::how_chosen(k, one_row, compare, &control),
            ))
            .child(note(
                "What they need",
                "Every test here is R’s own or Sandhill’s, run in this session’s R, but for two that need the Statistics kit: the mixed model uses its nlme, and Dunnett’s test its mvtnorm where a value is missing.",
            ))
            .child(note(
                "The words",
                "ANOVA: one test of whether any group differs. Block: something that makes values go up and down together, such as the day. p: how often a difference this large would turn up if the treatments did nothing.",
            )))
    }));
    beside_notes(d.beside, head, results, notes)
}

fn choices(d: &Rc<PageData>, ui: MeasureUi) -> Option<View> {
    let p = gp();
    let draft = draft(ui)?;
    let one_row = d
        .facts
        .one_row_is
        .as_ref()
        .and_then(Known::usable)
        .copied()
        .unwrap_or(OneRowIs::Sample);
    let wells = one_row == OneRowIs::Well;
    let (names, values, rows, sizes, gap) = ui.grid.with(|g| {
        // Several measures: the first measure stands for all (the same
        // test runs on each).
        if let Some(s) = &d.facts.several {
            let names = crate::quick::measure::several::groups(g, s);
            let v = crate::quick::measure::several::values(g, s, &s.measures[0]);
            let n = |i: usize| {
                names
                    .get(i)
                    .map_or(0, |name| v.iter().filter(|(_, vg, _)| vg == name).count())
            };
            let rows = crate::quick::measure::several::blocks(g, s).len().max(n(0));
            return (names.clone(), v.len(), rows, (n(0), n(1)), false);
        }
        let used = Used::of(&d.facts, g);
        let n: Vec<usize> = used.groups.iter().map(|(_, _, v)| v.len()).collect();
        (
            used.names(),
            used.count(),
            used.complete_rows(g),
            (
                n.first().copied().unwrap_or(0),
                n.get(1).copied().unwrap_or(0),
            ),
            used.lacks_one(g, wells),
        )
    });
    // The measures of several in which an experiment lacks a group.
    let gapped = match &d.facts.several {
        Some(s) if one_row == OneRowIs::Experiment => {
            (ui.grid).with(|g| crate::quick::measure::several::gapped(g, s))
        }
        _ => Vec::new(),
    };
    let runs = (ui.outcome).with(|o| words::Gap::runs(o.as_ref(), draft.compare));
    let control = spec::control(&d.facts, &names).unwrap_or_default();
    let pairs_there = draft.pairs.iter().filter(|p| spec::has_pair(&names, p));
    let pairs_there = pairs_there.count();
    let choices = |gap: words::Gap| {
        words::choices(
            names.len(),
            one_row,
            draft.compare,
            pairs_there,
            draft.compare_as,
            &control,
            values,
            rows,
            sizes,
            gap,
        )
    };
    let whole: Vec<String> = (d.facts.several.iter())
        .flat_map(|s| s.measures.iter().filter(|m| !gapped.contains(m)).cloned())
        .collect();
    let mut c = if gap || !gapped.is_empty() && whole.is_empty() {
        choices(runs)
    } else if gapped.is_empty() {
        choices(words::Gap::None)
    } else {
        words::choices_together(
            (&whole, choices(words::Gap::None)),
            (&gapped, choices(runs)),
        )
    };
    // The model that runs by itself is the suggested test already.
    if !wells && whole.is_empty() && runs == words::Gap::Mixed {
        let mixed = Some(sandhill_proto::GroupTest::Mixed);
        c.fit.retain(|o| o.test != mixed || draft.test == mixed);
    }
    if let Some(s) = &d.facts.several {
        let n = s.measures.len();
        c.reasons.push(format!(
            "{} measures, each tested on its own; every p is then adjusted across all their comparisons with {} (Benjamini and Hochberg’s from ten measures).",
            words::number_word_cap(n),
            if n >= 10 { "Benjamini and Hochberg’s" } else { "Holm’s" }
        ));
    }
    let label = |s: &str| line(s.to_string(), p.muted).w(px(140.0)).flex_none();
    let compare_track = track()
        .child(pill(
            &format!("Each group with {control}"),
            draft.compare == CompareWith::Control,
            move || set(ui, |d| d.compare = CompareWith::Control),
        ))
        .child(pill(
            "Every pair",
            draft.compare == CompareWith::EveryPair,
            move || set(ui, |d| d.compare = CompareWith::EveryPair),
        ))
        .child(if names.len() > 2 {
            pill(
                "Chosen pairs…",
                draft.compare == CompareWith::Pairs,
                move || set(ui, |d| d.compare = CompareWith::Pairs),
            )
            .test_id("measure-chosen-pairs")
        } else {
            view()
                .px(px(look::GAP_8))
                .child(t("Chosen pairs…").text_color(p.faint))
                .tip("With two groups there is one pair.")
        });
    let compare = view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_6))
        .child(label("Compare"))
        .child(compare_track);
    // The pairs to choose from, each later group with an earlier one.
    let pairs = (draft.compare == CompareWith::Pairs).then(|| {
        let mut row = view()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(look::GAP_8))
            .child(label("Pairs"));
        for (i, a) in names.iter().enumerate() {
            for b in &names[i + 1..] {
                let pair = [a.clone(), b.clone()];
                let on = draft.pairs.contains(&pair);
                row = row.child(checkbox(on, &format!("{b} with {a}"), move |on| {
                    let pair = pair.clone();
                    set(ui, |d| {
                        d.pairs.retain(|p| *p != pair);
                        if on {
                            d.pairs.push(pair.clone());
                        }
                    })
                }));
            }
        }
        row
    });
    let compare_as = view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(look::GAP_6))
        .child(label("As"))
        .child(
            track()
                .child(pill(
                    "Differences, as measured",
                    draft.compare_as == CompareAs::Differences,
                    move || set(ui, |d| d.compare_as = CompareAs::Differences),
                ))
                .child(pill(
                    "Ratios",
                    draft.compare_as == CompareAs::Ratios,
                    move || set(ui, |d| d.compare_as = CompareAs::Ratios),
                )),
        )
        .child(
            t("Ratios: “how many times higher”. For amounts, concentrations and intensities.")
                .text_color(p.muted),
        );
    let suggested_on = draft.test.is_none() && draft.correction.is_none();
    let mut reasons = view().gap(px(look::GAP_2));
    for r in &c.reasons {
        reasons = reasons.child(
            view()
                .flex_row()
                .gap(px(look::GAP_6))
                .child(t("•").text_color(p.muted))
                .child(t(r.clone()).flex_1().min_w(px(0.0)).text_color(p.muted)),
        );
    }
    let suggested = view()
        .gap(px(look::GAP_4))
        .p(px(look::GAP_8))
        .rounded(px(look::RADIUS))
        .border(px(if suggested_on { 1.0 } else { look::HAIRLINE }))
        .border_color(if suggested_on { p.text } else { p.line })
        .max_w(px(760.0))
        .test_id("measure-suggested")
        .on_press(move || {
            set(ui, |d| {
                d.test = None;
                d.correction = None;
            })
        })
        .child(super::suggested_name(c.suggested.clone()))
        .child(reasons);
    let mut col = view()
        .gap(px(look::GAP_8))
        .pt(px(look::GAP_6))
        .child(compare)
        .child(pairs)
        .child(compare_as)
        .child(suggested)
        .child(bold("Other tests that fit this table"));
    for (i, offer) in c.fit.iter().enumerate() {
        let (test, correction) = (offer.test, offer.correction);
        col = col.child(choice(
            (draft.test.is_some() || draft.correction.is_some())
                && draft.test == test
                && draft.correction.as_deref() == correction,
            &offer.title,
            &offer.detail,
            Some(Rc::new(move || {
                set(ui, |d| {
                    d.test = test;
                    d.correction = correction.map(String::from);
                })
            })),
            &format!("measure-fit-{i}"),
        ));
    }
    col = col.child(bold("Tests that do not fit, and why"));
    for (i, offer) in c.misfit.iter().enumerate() {
        col = col.child(choice(
            false,
            &offer.title,
            &offer.detail,
            None,
            &format!("measure-misfit-{i}"),
        ));
    }
    Some(col)
}

pub(super) fn footer(d: &PageData, a: &Actions, ui: MeasureUi) -> View {
    let groups = d.facts.groups.value.clone();
    let use_test = a.use_test.clone();
    let escape = ui;
    on_key("escape", move |_| escape.panel.set(Panel::None));
    // Chosen pairs wait for at least one pair.
    view().child(dynamic(move || {
        let ready = draft(ui).is_some_and(|d| {
            let there = d.pairs.iter().any(|p| spec::has_pair(&groups, p));
            d.compare != CompareWith::Pairs || there
        });
        let use_test = use_test.clone();
        Some(footer_bar(
            None,
            if ready {
                "Nothing changes until you choose."
            } else {
                "Tick at least one pair."
            }
            .into(),
            vec![
                small_button("Cancel", Kind::Plain, true, move || {
                    ui.panel.set(Panel::None)
                })
                .test_id("measure-choose-cancel"),
                small_button(
                    // X and Y (`p3-curve-choose`): Use This Curve.
                    match draft(ui).and_then(|d| d.xy) {
                        Some(x) if x.curve == Some(sandhill_proto::CurveModel::Line) => {
                            "Use This Line"
                        }
                        Some(_) => "Use This Curve",
                        None => "Use This Test",
                    },
                    Kind::Primary,
                    ready,
                    move || {
                        if let Some(mut d) = draft(ui) {
                            // What was typed in Change…'s boxes: the value
                            // the bottom is fixed at, the dilution.
                            if let Some(x) = d.xy.as_mut() {
                                x.dilution = ui.dilution.get_untracked();
                                let at = ui.fix_value.get_untracked();
                                if !x.bottom.is_empty() && x.bottom != "0" && !at.trim().is_empty()
                                {
                                    x.bottom = at.trim().to_string();
                                }
                            }
                            ui.panel.set(Panel::None);
                            use_test(d);
                        }
                    },
                )
                .test_id("measure-use-test"),
            ],
        ))
    }))
}
