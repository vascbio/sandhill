//! Find Enriched Pathways' choices (`crate::quick::pathways`), one view for
//! Explore's card and the guided Pathways step, and the plots of results
//! (`app/src/view/quick/pathways.rs`).

use nsh_core::prelude::*;
use sandhill_proto::{QuickCardTable, QuickEnrichSettings, QuickGeneSets};

use super::{GUIDE_NUMBER_FIELD, gp, heading, line, small_button};
use crate::look;
use crate::quick::pathways::{self as choices, METHODS, enrich_runs, run_label};
use crate::quick::{Quick, placeholder};
use crate::welcome::widgets::{self, Kind};
use crate::workbench::Workbench;

/// Find Enriched Pathways for a results table: the choices, what they
/// still need, and the plots of the session's results from it (Juanjose,
/// 2026-11-21).
pub(crate) fn find_pathways(wb: &Workbench, q: &Quick, table: &QuickCardTable) -> View {
    let p = gp();
    let blocked = wb.quick_enrich_request(table, &[]).err();
    let results: Vec<_> = enrich_runs(&q.enriched)
        .filter(|(from, _)| **from == table.name)
        .map(|(_, settings)| (run_label(settings), settings.clone()))
        .collect();
    let mut body = view().gap(px(look::GAP_6)).items_start().child(pathways(
        wb,
        q,
        blocked,
        "Find Enriched Pathways",
        |wb| wb.quick_enrich(),
    ));
    if !results.is_empty() {
        body = body.child(line("Plots of the results found here:", p.muted));
    }
    body.child(pathway_plots(wb, q, results))
}

/// The method, gene sets and cutoffs, kept on the card; what a run still
/// needs (`blocked`); and the button that runs it. Every choice starts at
/// its default, so the button works at once.
pub fn pathways(
    wb: &Workbench,
    q: &Quick,
    blocked: Option<&'static str>,
    run_label: &'static str,
    run: fn(&Workbench),
) -> View {
    let p = gp();
    let busy = q.busy.is_some() || q.loaded_in.is_none();
    let mut body = pathway_choices(wb, q);
    if let Some(message) = blocked {
        body = body.child(line(message, p.warn));
    }
    let wb = wb.clone();
    body.child(small_button(
        run_label,
        Kind::Primary,
        !busy && blocked.is_none(),
        move || run(&wb),
    ))
}

/// A choice among several: the chosen one is the primary button.
fn choice(label: &str, chosen: bool, act: impl Fn() + 'static) -> View {
    small_button(
        label,
        if chosen { Kind::Primary } else { Kind::Plain },
        true,
        act,
    )
}

/// A number field whose value is kept on the card as it is typed.
fn number(wb: &Workbench, value: Signal<String>, placeholder: &str, on: bool) -> View {
    let wb = wb.clone();
    let field = super::field(value, placeholder)
        .on_change(move |t: &str| {
            value.set(t.to_string());
            wb.quick_keep_typed_enrichment();
        })
        .w(px(GUIDE_NUMBER_FIELD));
    let holder = view().child(field);
    if on {
        holder
    } else {
        widgets::enabled(holder, false)
    }
}

pub fn pathway_choices(wb: &Workbench, q: &Quick) -> View {
    let p = gp();
    let chosen = &q.card.enrichment;
    // ATAC-seq: regions give no ranking of genes, so no GSEA; its runs use
    // clusterProfiler when GSEA was chosen elsewhere.
    let regions = q
        .analysis
        .as_ref()
        .is_some_and(crate::quick::guided::atac_steps::is_atac);
    let peaks = q
        .analysis
        .as_ref()
        .is_some_and(|a| a.kind == sandhill_proto::GuidedKind::ChipCut);
    let shown_method = if regions && chosen.method.is_gsea() {
        sandhill_proto::QuickEnrichMethod::ClusterProfiler
    } else {
        chosen.method
    };
    let mut methods = view().flex_row().flex_wrap().gap(px(look::GAP_4));
    for method in METHODS
        .into_iter()
        .filter(|method| !(regions && method.is_gsea()))
    {
        let wb = wb.clone();
        methods = methods.child(choice(
            choices::method_label(method),
            shown_method == method,
            move || wb.quick_set_enrichment(|c| c.method = method),
        ));
    }
    let mut sets = view().flex_row().flex_wrap().gap(px(look::GAP_4));
    for set in QuickGeneSets::ALL {
        let wb = wb.clone();
        sets = sets.child(choice(
            choices::sets_label(set),
            chosen.sets == set,
            move || {
                if set == QuickGeneSets::Gmt {
                    wb.quick_choose_gmt();
                } else {
                    wb.quick_set_enrichment(|c| c.sets = set);
                }
            },
        ));
    }
    let mut body = view()
        .gap(px(look::GAP_6))
        .items_start()
        .child(line(
            if peaks {
                "Gene sets shared by more of the genes near changed peaks than chance would give, for gained and lost apart, with every gene near a tested peak as the background."
            } else if regions {
                "Gene sets shared by more of the genes near changed regions than chance would give, for opened and closed apart, with every gene near a tested region as the background."
            } else {
                choices::method_explanation(chosen.method)
            },
            p.muted,
        ))
        .child(heading("Method"))
        .child(methods)
        .child(choices::method_note(shown_method).map(|t| line(t, p.muted)));
    if regions {
        // Question 791: every changed region by default.
        let (every, promoters) = (wb.clone(), wb.clone());
        body = body
            .child(heading(if peaks { "Peaks" } else { "Regions" }))
            .child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(look::GAP_4))
                    .child(choice(
                        if peaks {
                            "Every changed peak"
                        } else {
                            "Every changed region"
                        },
                        !chosen.promoters_only,
                        move || every.quick_set_enrichment(|c| c.promoters_only = false),
                    ))
                    .child(choice(
                        if peaks {
                            "Only peaks at promoters"
                        } else {
                            "Only regions at promoters"
                        },
                        chosen.promoters_only,
                        move || promoters.quick_set_enrichment(|c| c.promoters_only = true),
                    )),
            )
            .child(line(
                "Promoters: within 3 kb of a gene start, as Nearby genes found them.",
                p.muted,
            ));
    }
    body = body.child(heading("Gene sets")).child(sets);
    for note in choices::sets_notes(chosen) {
        body = body.child(line(note, p.muted));
    }
    if chosen.sets == QuickGeneSets::Gmt {
        let wb = wb.clone();
        body = body.child(small_button(
            if chosen.gmt.is_some() {
                "Choose Another File…"
            } else {
                "Choose a File…"
            },
            Kind::Plain,
            true,
            move || wb.quick_choose_gmt(),
        ));
    }
    let sizes = choices::sizes_apply(chosen);
    let merge = choices::simplify_applies(chosen);
    body = body.child(heading("Cutoffs"));
    if let Some(inputs) = q.inputs {
        let words = |s: &'static str| line(s, if sizes { p.text } else { p.muted });
        body = body
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(look::GAP_4))
                    .child(line("Terms with an adjusted p below", p.text))
                    .child(number(wb, inputs.term_padj, placeholder::TERM_PADJ, true)),
            )
            .child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(px(look::GAP_4))
                    .child(words("Gene sets of"))
                    .child(number(wb, inputs.min_size, placeholder::MIN_SIZE, sizes))
                    .child(words("to"))
                    .child(number(wb, inputs.max_size, placeholder::MAX_SIZE, sizes))
                    .child(words("genes")),
            );
    }
    if !sizes {
        body = body.child(line(
            "g:Profiler doesn't take gene set sizes: it tests gene sets of every size.",
            p.muted,
        ));
    }
    let simplify = wb.clone();
    let tick = widgets::checkbox(
        chosen.simplify && merge,
        "Merge similar GO terms",
        move |yes| simplify.quick_set_enrichment(|c| c.simplify = yes),
    );
    body = body.child(if merge {
        tick
    } else {
        widgets::enabled(tick, false)
    });
    if !merge {
        body = body.child(line(
            "Merging similar terms is for over-representation with clusterProfiler on GO.",
            p.muted,
        ));
    }
    body
}

/// Each result `(what it is, its settings)` with its plots a click away:
/// they draw again from `results/<object>.rds` after a restart.
pub fn pathway_plots(
    wb: &Workbench,
    q: &Quick,
    results: Vec<(String, QuickEnrichSettings)>,
) -> Option<View> {
    if results.is_empty() {
        return None;
    }
    let p = gp();
    let busy = q.busy.is_some() || q.loaded_in.is_none();
    let mut list = view().gap(px(look::GAP_6));
    for (label, settings) in results {
        list = list.child(
            view()
                .items_start()
                .gap(px(look::GAP_4))
                .child(line(label, p.text))
                .child(pathway_plot_buttons(wb, &settings, busy)),
        );
    }
    Some(list)
}

pub fn pathway_plot_buttons(wb: &Workbench, settings: &QuickEnrichSettings, busy: bool) -> View {
    let mut row = view().flex_row().flex_wrap().gap(px(look::GAP_6));
    for &plot in choices::result_plots(settings.choices.method) {
        let (wb, settings) = (wb.clone(), settings.clone());
        row = row.child(small_button(
            choices::plot_button(plot),
            Kind::Plain,
            !busy,
            move || {
                wb.plot_window
                    .after_press(&wb, || wb.quick_draw_enrichment(plot, &settings));
            },
        ));
    }
    row
}
