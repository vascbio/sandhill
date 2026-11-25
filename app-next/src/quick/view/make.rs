//! Make Plots (`render_quick_make`, `render_colour_choice`): a button for
//! each plot the table can make; one that can't be made yet says what it
//! needs.

use nsh_core::prelude::*;
use sandhill_proto::{QuickCardTable, QuickPlot, QuickTableKind};

use super::{GUIDE_FORM_FIELD, field, gp, line, small_button, with_tip};
use crate::look;
use crate::quick::{Quick, colour_factor, factors, missing, placeholder, plot_label, plots_for};
use crate::welcome::widgets::Kind;
use crate::workbench::Workbench;

pub(crate) fn make(wb: &Workbench, q: &Quick, table: &QuickCardTable) -> View {
    let p = gp();
    let kind = table
        .kind
        .usable()
        .copied()
        .unwrap_or(QuickTableKind::Unknown);
    let plots = plots_for(kind);
    if plots.is_empty() {
        return view().child(line(
            match kind {
                QuickTableKind::SampleSheet => {
                    "A sample sheet has nothing to plot on its own. Its factors can be set on a counts table's card."
                }
                _ => "Choose what this table is above to see what can be made from it.",
            },
            p.muted,
        ));
    }
    let busy = q.busy.is_some() || q.loaded_in.is_none();
    let mut list = view()
        .items_start()
        .gap(px(look::GAP_4))
        .child(colour_choice(wb, q, table));
    for &plot in plots {
        if plot == QuickPlot::GeneByGroup
            && let Some(inputs) = q.inputs
        {
            let enter = wb.clone();
            list = list.child(
                field(inputs.gene, placeholder::GENE)
                    .on_submit(move |_: &str| enter.quick_make(QuickPlot::GeneByGroup))
                    .w(px(GUIDE_FORM_FIELD)),
            );
        }
        // The gene typed is read as it is typed, so the button wakes.
        let (wb, table, gene) = (wb.clone(), table.clone(), q.inputs.map(|i| i.gene));
        list = list.child(dynamic(move || {
            let show_gene = gene.map(|g| g.get()).unwrap_or_default();
            let needs = missing(&table, plot, &show_gene);
            let tip = (!needs.is_empty()).then(|| format!("Needs {}.", needs.join(", ")));
            let wb = wb.clone();
            with_tip(
                view().child(small_button(
                    plot_label(plot),
                    Kind::Plain,
                    !busy && tip.is_none(),
                    move || wb.quick_make(plot),
                )),
                tip,
            )
        }));
    }
    list
}

/// "Colour samples by" when more than one factor covers the samples.
pub fn colour_choice(wb: &Workbench, q: &Quick, table: &QuickCardTable) -> Option<View> {
    let p = gp();
    let samples = table.samples.as_ref()?.usable()?;
    let choices: Vec<_> = factors(&q.card)
        .iter()
        .filter(|f| f.assignments.iter().any(|(s, _)| samples.contains(s)))
        .collect();
    if choices.len() <= 1 {
        return None;
    }
    let chosen = colour_factor(&q.card, table, q.colour_by.as_deref());
    let mut row = view().flex_row().flex_wrap().gap(px(look::GAP_4));
    for factor in choices {
        let picked = chosen.is_some_and(|c| c.name == factor.name);
        let (wb, name) = (wb.clone(), factor.name.clone());
        row = row.child(small_button(
            &factor.name,
            if picked { Kind::Primary } else { Kind::Plain },
            true,
            move || {
                let name = name.clone();
                wb.update_quick(|q| q.colour_by = Some(name))
            },
        ));
    }
    Some(
        view()
            .gap(px(look::GAP_4))
            .child(line("Colour samples by", p.muted))
            .child(row),
    )
}
