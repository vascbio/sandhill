//! What is left out, on the page of every kind of table: the values that
//! are, each with Put Back, and what must be said until the person has
//! answered it: a result made before that used other values, a value
//! left out once that can't be found, a table whose X can't be told, a
//! standard curve worked out the way it was before.

use sandhill_proto::CurveWeights;

use super::*;

/// The values left out, each with Put Back.
pub(super) fn left_notes(
    facts: &MeasureFacts,
    grid: &super::super::grid::Grid,
    a: &Actions,
) -> Vec<View> {
    kept::left(facts, grid)
        .into_iter()
        .filter(|l| l.applies)
        .map(|l| {
            let name = match &facts.several {
                Some(s) => several::cell_words(
                    grid,
                    s,
                    l.pos.row - 1,
                    l.said.measure.as_deref().unwrap_or(""),
                ),
                None => words::value_name(&l.said),
            };
            view()
                .gap(px(look::GAP_2))
                .child(check(
                    format!("{name} is left out: {}.", l.said.reason),
                    false,
                ))
                .child(
                    row()
                        .pl(px(look::GAP_12 + look::GAP_4))
                        .child(put_back(l.pos, a)),
                )
        })
        .collect()
}

fn put_back(pos: Pos, a: &Actions) -> View {
    let back = a.put_back.clone();
    small_button("Put Back", Kind::Plain, true, move || back(pos))
}

/// "2 values left out, said in the methods.", as they were when the result
/// was made; none when no value was.
pub(super) fn left_line(outcome: &Outcome, one: &str, many: &str) -> Option<String> {
    let n = outcome.spec.left_out.len();
    (n > 0).then(|| {
        format!(
            "{} left out, said in the methods.",
            words::plural(n, one, many)
        )
    })
}

/// Over the page: what the result counts though it was left out, and what
/// only the person can say.
pub(super) fn first(d: &PageData, a: &Actions, ui: MeasureUi) -> Option<View> {
    let facts = &d.facts;
    ui.grid.with(|grid| {
        let mut said: Vec<View> = Vec::new();
        if let Some(why) = &facts.outdated {
            said.push(stop(
                "Out of date".into(),
                format!("{why} Work it out again for the new one."),
            ));
        }
        if facts
            .xy
            .as_ref()
            .is_some_and(crate::quick::measure::xy::weighs_as_before)
        {
            let none = (ui.outcome).with(|o| o.as_ref().is_some_and(super::xy::flat));
            said.push(weighs_as_before(a, none));
        }
        if facts.gave_amounts && (ui.outcome).with(|o| o.as_ref().is_some_and(super::xy::flat)) {
            said.push(stop(
                "The result made before gave amounts".into(),
                words::GAVE_AMOUNTS.into(),
            ));
        }
        if let Some(or_else) = kept::which_x(facts, grid) {
            said.push(which_x(&or_else, grid.used_rows().len(), a));
        }
        for (n, l) in kept::unsettled(facts) {
            let fitting = kept::fitting(l, facts, grid);
            // The cell it may be back in, else the one that the person picks.
            let back = kept::back_at(l, grid);
            let at = back.unwrap_or(grid.active);
            let picked = kept::name_at(facts, grid, at)
                .filter(|_| !grid.text(at).is_empty() && grid.left_out(at).is_none());
            let (out, count) = (a.settle.clone(), a.settle.clone());
            let many = fitting > 1 && back.is_none();
            let question = match (back, &picked) {
                (Some(_), Some(name)) => words::back(name, &l.reason),
                _ => format!(
                    "{} Pick the value in the table and leave it out again, or count {}.",
                    words::unsettled(l, fitting),
                    if many { "them" } else { "it" }
                ),
            };
            let (label, can) = match picked {
                Some(name) => (format!("Leave Out {name}"), true),
                None => ("Leave Out the Picked Value".to_string(), false),
            };
            said.push(
                stop("Is this left out?".into(), question)
                    .test_id("measure-unsettled")
                    .child(
                        row()
                            .gap(px(look::GAP_6))
                            .pt(px(look::GAP_4))
                            .child(
                                small_button(&label, Kind::Primary, can, move || out(n, Some(at)))
                                    .test_id("measure-settle-out"),
                            )
                            .child(
                                small_button(
                                    if many { "Count Them" } else { "Count It" },
                                    Kind::Plain,
                                    true,
                                    move || count(n, None),
                                )
                                .test_id("measure-settle-count"),
                            ),
                    ),
            );
        }
        // Not while a name is typed, nor while the table waits for one.
        let waits = spec::waiting(facts, grid);
        if !ui.typing() && matches!(waits, None | Some(Waiting::NoPairs)) {
            let groups = &facts.groups.value;
            if let Some((gone, now)) = spec::control_gone(facts, groups) {
                let said_ = stop(
                    "The control is gone".into(),
                    words::control_gone(&gone, &now),
                );
                said.push(said_.test_id("measure-control-gone"));
            }
            let pairs = spec::pairs_gone(facts, groups);
            if !pairs.is_empty() {
                let compared = ui.outcome.with(Option::is_some);
                let title = if pairs.len() == 1 {
                    "A chosen pair is gone"
                } else {
                    "Chosen pairs are gone"
                };
                said.push(
                    stop(title.into(), words::pairs_gone(&pairs, compared))
                        .test_id("measure-pairs-gone"),
                );
            }
        }
        for l in kept::not_applied(facts, grid) {
            let why = if facts.counts.is_some() {
                "a table of counts uses every box"
            } else {
                "the table is read another way now, with no value there"
            };
            said.push(
                stop(
                    "Counted all the same".into(),
                    format!(
                        "{} is left out ({}), but {why}: the result counts it.",
                        words::value_name(&l.said),
                        l.said.reason
                    ),
                )
                .child(row().pt(px(look::GAP_4)).child(put_back(l.pos, a))),
            );
        }
        (!said.is_empty()).then(|| {
            column()
                .gap(px(look::GAP_8))
                .pb(px(look::GAP_8))
                .children(said)
        })
    })
}

/// A standard curve of fluorescence or luminescence, from before its wells
/// could be weighted: its amounts stay until the person says.
fn weighs_as_before(a: &Actions, none: bool) -> View {
    let (new, before) = (a.xy_weights.clone(), a.xy_weights.clone());
    stop(
        "Worked out the way it was before".into(),
        if none {
            words::WEIGHS_AS_BEFORE_NONE.into()
        } else {
            words::WEIGHS_AS_BEFORE.into()
        },
    )
    .test_id("measure-weighs-as-before")
    .child(
        row()
            .gap(px(look::GAP_6))
            .pt(px(look::GAP_4))
            .child(
                small_button("Weight by 1/Y²", Kind::Primary, true, move || {
                    new(CurveWeights::Auto)
                })
                .test_id("measure-weigh"),
            )
            .child(
                small_button("Keep It So", Kind::Plain, true, move || {
                    before(CurveWeights::Equal)
                })
                .test_id("measure-weigh-as-before"),
            ),
    )
}

/// Which column is X, in a table that an older Sandhill wrote and opened
/// again: the first column, or the rows' names.
fn which_x(or_else: &kept::OrElse, rows: usize, a: &Actions) -> View {
    let p = gp();
    let column_name = match or_else {
        kept::OrElse::FirstColumn(heading) if !heading.is_empty() => heading.as_str(),
        kept::OrElse::FirstColumn(_) => "The first column of numbers",
        kept::OrElse::NoX => "None: the table has no X",
    };
    let (first, names) = (a.which_x.clone(), a.which_x.clone());
    column()
        .gap(px(look::GAP_6))
        .p(px(look::GAP_8))
        .rounded(px(look::RADIUS))
        .border(px(look::HAIRLINE))
        .border_color(p.line)
        .bg(p.chrome)
        .max_w(px(640.0))
        .test_id("measure-which-x")
        .child(bold("Which column is X?"))
        .child(line(
            "An older Sandhill gave rows without a name their numbers, and may have taken those as X.",
            p.muted,
        ))
        .child(choice(
            false,
            column_name,
            "The rows have no names: 1, 2, 3… are only their numbers.",
            Some(Rc::new(move || first(false))),
            "measure-x-column",
        ))
        .child(choice(
            false,
            "The rows’ names",
            &format!("X goes from 1 to {rows}, as typed before the rows."),
            Some(Rc::new(move || names(true))),
            "measure-x-names",
        ))
}
