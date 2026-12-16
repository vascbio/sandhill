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

/// The method, gene sets and cutoffs, kept on the card, with what they
/// mean under them (Explore a Table has no right column); what a run still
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
    let form = pathway_form(wb, q);
    let mut body = form.choices.child(form.help.pt(px(look::GAP_8)));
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

thread_local! {
    /// The open Method, Regions or Gene sets menu, and where it is.
    static MENU: Signal<Option<(Menu, Point<Points>)>> =
        nsh_core::element::create_root(|| signal(None)).1;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Menu {
    Method,
    Regions,
    Sets,
}

fn menu() -> Signal<Option<(Menu, Point<Points>)>> {
    MENU.with(|m| *m)
}

/// A number field whose value is kept on the card as it is typed.
fn number(wb: &Workbench, value: Signal<String>, placeholder: &str) -> View {
    let wb = wb.clone();
    let field = super::field(value, placeholder)
        .on_change(move |t: &str| {
            value.set(t.to_string());
            wb.quick_keep_typed_enrichment();
        })
        .w(px(GUIDE_NUMBER_FIELD));
    view().child(field)
}

/// The form's two parts (Juanjose, 2026-12-16, pathways-plan P1, option C,
/// as Find changed genes' `DeView`): the choices, short, and what the
/// chosen ones mean, which the Guide puts in its right column and Explore a
/// Table under the choices.
pub struct PathwaysView {
    pub choices: View,
    pub help: View,
}

/// A menu's button: the chosen one and a chevron; its rows open under the
/// press, each `(label, act)`.
fn choice_menu(
    which: Menu,
    chosen: String,
    id: &'static str,
    rows: Vec<(String, std::rc::Rc<dyn Fn()>)>,
) -> View {
    let open = menu();
    let button = widgets::button(
        &chosen,
        Some("chevron.down"),
        Kind::Plain,
        widgets::Size::Row,
    )
    .test_id(id)
    .on_press(move |ev: &PressEvent| open.set(Some((which, ev.page_position))));
    view().child(button).child(dynamic(move || {
        let (shown, at) = open.get()?;
        if shown != which {
            return None;
        }
        let items = rows
            .iter()
            .enumerate()
            .map(|(index, (label, act))| {
                let act = act.clone();
                super::differential::menu_row(label, move || {
                    open.set(None);
                    act();
                })
                .test_id(&format!("{id}-choice-{index}"))
            })
            .collect();
        Some(widgets::popup_menu(at, items, move || open.set(None)))
    }))
}

pub fn pathway_form(wb: &Workbench, q: &Quick) -> PathwaysView {
    use super::differential::{help_line, help_part};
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
    let mut body = view().gap(px(look::GAP_6)).items_start();
    let mut help = view().gap(px(look::GAP_12)).min_w(px(0.0));

    // Method, a menu (his note on P1: "Method也改成下拉列表框的形式").
    let methods = METHODS
        .into_iter()
        .filter(|method| !(regions && method.is_gsea()))
        .map(|method| {
            let wb = wb.clone();
            let act: std::rc::Rc<dyn Fn()> =
                std::rc::Rc::new(move || wb.quick_set_enrichment(|c| c.method = method));
            (choices::method_label(method).to_string(), act)
        })
        .collect();
    body = body.child(heading("Method")).child(choice_menu(
        Menu::Method,
        choices::method_label(shown_method).into(),
        "pathways-method",
        methods,
    ));
    let mut method_help = vec![help_line(if peaks {
        "Gene sets shared by more of the genes near changed peaks than chance would give, for gained and lost apart, with every gene near a tested peak as the background."
    } else if regions {
        "Gene sets shared by more of the genes near changed regions than chance would give, for opened and closed apart, with every gene near a tested region as the background."
    } else {
        choices::method_explanation(shown_method)
    })];
    method_help.extend(choices::method_note(shown_method).map(help_line));
    // What the method doesn't take isn't shown (P3): its help says so.
    if !choices::sizes_apply(chosen) {
        method_help.push(help_line(
            "g:Profiler tests gene sets of every size, so it has no sizes to choose.",
        ));
    }
    help = help.child(help_part(
        format!("The method: {}", choices::method_label(shown_method)),
        method_help,
    ));

    if regions {
        // Question 791: every changed region by default.
        let (every, promoters) = if peaks {
            ("Every changed peak", "Only peaks at promoters")
        } else {
            ("Every changed region", "Only regions at promoters")
        };
        let rows = [(every, false), (promoters, true)]
            .into_iter()
            .map(|(label, only)| {
                let wb = wb.clone();
                let act: std::rc::Rc<dyn Fn()> =
                    std::rc::Rc::new(move || wb.quick_set_enrichment(|c| c.promoters_only = only));
                (label.to_string(), act)
            })
            .collect();
        let shown = if chosen.promoters_only {
            promoters
        } else {
            every
        };
        body = body
            .child(heading(if peaks { "Peaks" } else { "Regions" }))
            .child(choice_menu(
                Menu::Regions,
                shown.into(),
                "pathways-regions",
                rows,
            ));
        help = help.child(help_part(
            format!("{}: {shown}", if peaks { "Peaks" } else { "Regions" }),
            vec![help_line(
                "Promoters: within 3 kb of a gene start, as Nearby genes found them.",
            )],
        ));
    }

    // Gene sets, a menu (P1, as Batch handling): where they come from and
    // KEGG's licence are said in the help.
    let sets = QuickGeneSets::ALL
        .into_iter()
        .map(|set| {
            let wb = wb.clone();
            let act: std::rc::Rc<dyn Fn()> = std::rc::Rc::new(move || {
                if set == QuickGeneSets::Gmt {
                    wb.quick_choose_gmt();
                } else {
                    wb.quick_set_enrichment(|c| c.sets = set);
                }
            });
            (choices::sets_label(set).to_string(), act)
        })
        .collect();
    body = body.child(heading("Gene sets")).child(choice_menu(
        Menu::Sets,
        choices::sets_name(chosen),
        "pathways-sets",
        sets,
    ));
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
    help = help.child(help_part(
        format!("The gene sets: {}", choices::sets_name(chosen)),
        choices::sets_notes(chosen)
            .into_iter()
            .map(help_line)
            .collect(),
    ));

    // The cutoffs in one line, Change… opening them in place (as Find
    // changed genes' cutoffs line).
    let merge = choices::simplify_applies(chosen);
    let editing = q.open == Some(crate::quick::Item::PathwayCutoffs);
    let toggle = wb.clone();
    body = body.child(heading("Cutoffs")).child(
        view()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(look::GAP_8))
            .child(line(choices::cutoffs_words(chosen), gp().text).test_id("pathways-cutoffs"))
            .child(
                small_button(
                    if editing { "Hide Cutoffs" } else { "Change…" },
                    Kind::Plain,
                    true,
                    move || toggle.quick_toggle(crate::quick::Item::PathwayCutoffs),
                )
                .test_id("pathways-cutoffs-change"),
            ),
    );
    if editing && let Some(inputs) = q.inputs {
        let p = gp();
        body = body.child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_4))
                .child(line("Terms with an adjusted p below", p.text))
                .child(number(wb, inputs.term_padj, placeholder::TERM_PADJ)),
        );
        if choices::sizes_apply(chosen) {
            body = body.child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(px(look::GAP_4))
                    .child(line("Gene sets of", p.text))
                    .child(number(wb, inputs.min_size, placeholder::MIN_SIZE))
                    .child(line("to", p.text))
                    .child(number(wb, inputs.max_size, placeholder::MAX_SIZE))
                    .child(line("genes", p.text)),
            );
        }
        if merge {
            let simplify = wb.clone();
            body = body.child(widgets::checkbox(
                chosen.simplify,
                "Merge similar GO terms",
                move |yes| simplify.quick_set_enrichment(|c| c.simplify = yes),
            ));
        }
    }
    if merge {
        help = help.child(help_part(
            "Merge similar GO terms",
            vec![help_line(
                "Of each group of GO terms that share most of their genes, it keeps the most significant (clusterProfiler’s simplify). Only over-representation with clusterProfiler on GO takes it.",
            )],
        ));
    }
    PathwaysView {
        choices: body,
        help,
    }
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
