//! What we know: the facts about the table picked and the session's own,
//! each opening to its choices (`render_quick_card`, `fact`,
//! `render_choices` in `app/src/view/quick.rs`), gene symbols, the
//! cutoffs, and the AI's suggestions.

use nsh_core::prelude::*;
use sandhill_proto::{
    Known, QuickCardTable, QuickColumnKind, QuickCutoffs, QuickFrom, QuickTableKind, QuickValues,
};

use super::{FACT_LABEL, GUIDE_NUMBER_FIELD, field, gp, line, pill, small_button, tiny};
use crate::icons::icon;
use crate::look;
use crate::quick::{
    Edit, Item, Quick, colour_factor, comparison, from_label, ids_label, kind_label, placeholder,
    values_label,
};
use crate::welcome::widgets::Kind;
use crate::workbench::Workbench;

/// The table names genes by Ensembl or Entrez IDs, which symbols can
/// replace on plots.
pub(crate) fn ids_to_name(table: &QuickCardTable) -> bool {
    table.gene.as_ref().and_then(Known::usable).is_some()
        && matches!(
            table.gene_ids.as_ref().and_then(Known::usable),
            Some(sandhill_proto::GeneIds::Ensembl | sandhill_proto::GeneIds::Entrez)
        )
}

/// The facts about the table picked, and the session's own.
pub(crate) fn card(wb: &Workbench, q: &Quick, table: &QuickCardTable) -> View {
    let p = gp();
    let kind = table
        .kind
        .usable()
        .copied()
        .unwrap_or(QuickTableKind::Unknown);
    let mut card = view().gap(px(look::GAP_2)).w_full();
    if table.dates > 0 {
        card = card.child(line(
            format!(
                "{} gene names look like dates Excel made (1-Mar, 2-Sep). Those genes can't be matched by name.",
                table.dates
            ),
            p.warn,
        ));
    }
    if let Some(question) = &table.question {
        card = card.child(line(
            format!("{question} Choose below what the table is."),
            p.warn,
        ));
    }
    card = card.child(fact(
        wb,
        q,
        Item::Kind,
        "Table",
        table
            .kind
            .usable()
            .map(|_| (kind_label(kind).to_string(), table.kind.from)),
    ));
    let column = |known: &Option<Known<String>>| {
        known
            .as_ref()
            .and_then(|k| Some((k.usable()?.clone(), k.from)))
    };
    let gene = table
        .gene
        .as_ref()
        .filter(|g| g.usable().is_some())
        .map(|g| {
            let ids = table
                .gene_ids
                .as_ref()
                .and_then(Known::usable)
                .map(|&i| format!(" ({})", ids_label(i)))
                .unwrap_or_default();
            (format!("{}{ids}", g.value), g.from)
        });
    let values = || {
        table
            .values
            .as_ref()
            .and_then(|v| Some((values_label(*v.usable()?).to_string(), v.from)))
    };
    match kind {
        QuickTableKind::Results => {
            card = card
                .child(fact(wb, q, Item::Gene, "Genes", gene))
                .child(symbols_line(wb, q, table, true))
                .child(fact(wb, q, Item::Fc, "Fold change", column(&table.fc)))
                .child(fact(wb, q, Item::Padj, "Adjusted p", column(&table.padj)))
                .child(fact(wb, q, Item::Mean, "Average", column(&table.mean)));
            if let Some(samples) = table.samples.as_ref().and_then(Known::usable) {
                card = card
                    .child(fact(wb, q, Item::Values, "Sample values", values()))
                    .child(fact(
                        wb,
                        q,
                        Item::Groups,
                        "Sample factors",
                        factor_summary(q, samples),
                    ));
            }
            let positive = comparison(&q.card, table)
                .filter(|c| c.usable().is_some())
                .map(|c| {
                    (
                        format!("higher in {} than in {}", c.value.higher, c.value.lower),
                        c.from,
                    )
                });
            card = card.child(fact(wb, q, Item::Comparison, "Positive means", positive));
            let omnibus = table.differential.as_ref().is_some_and(|info| info.omnibus);
            if omnibus {
                card = card.child(line(
                    "P-values test the full design against the reduced design. Fold changes show the chosen comparison.",
                    p.muted,
                ));
            }
            card = card.child(fact(
                wb,
                q,
                Item::Cutoffs,
                "Cutoffs",
                Some((
                    if omnibus {
                        format!("adjusted p below {}", q.card.cutoffs.padj)
                    } else {
                        format!(
                            "adjusted p below {}, |log2 fold change| above {}",
                            q.card.cutoffs.padj, q.card.cutoffs.lfc
                        )
                    },
                    QuickFrom::Told,
                )),
            ));
        }
        QuickTableKind::Counts | QuickTableKind::Normalized => {
            let samples = table.samples.as_ref().and_then(Known::usable);
            card = card
                .child(fact(wb, q, Item::Gene, "Genes", gene))
                .child(symbols_line(wb, q, table, true))
                .child(
                    line(format!("{} samples", samples.map_or(0, Vec::len)), p.muted)
                        .pl(px(FACT_LABEL)),
                )
                .child(fact(wb, q, Item::Values, "Values", values()));
            if let Some(samples) = samples {
                card = card.child(fact(
                    wb,
                    q,
                    Item::Groups,
                    "Sample factors",
                    factor_summary(q, samples),
                ));
            }
        }
        QuickTableKind::Enrichment => {
            card = card
                .child(fact(wb, q, Item::Term, "Terms", column(&table.term)))
                .child(fact(wb, q, Item::Padj, "Adjusted p", column(&table.padj)))
                .child(fact(wb, q, Item::Count, "Gene count", column(&table.count)))
                .child(fact(wb, q, Item::Ratio, "Gene ratio", column(&table.ratio)));
        }
        QuickTableKind::SampleSheet | QuickTableKind::Unknown => {}
    }
    // No Quick Plot needs the organism: it shows once known, or when gene
    // symbols need it.
    let organism = q.card.organism.as_ref().filter(|o| o.usable().is_some());
    if organism.is_some() || ids_to_name(table) {
        card = card.child(fact(
            wb,
            q,
            Item::Organism,
            "Organism",
            organism.map(|o| (o.value.clone(), o.from)),
        ));
    }
    card
}

/// Under the genes: gene symbols for Ensembl or Entrez IDs (Juanjose,
/// 2026-11-19; `docs/design/gene-symbols-plan.md`): Add Gene Symbols, or,
/// once added, Use IDs Instead. `indent` lines it up with the card's
/// facts; the guided samples card stacks the text and action.
pub fn symbols_line(wb: &Workbench, q: &Quick, table: &QuickCardTable, indent: bool) -> View {
    let p = gp();
    if !ids_to_name(table) {
        return view();
    }
    // Guided analyses also wait while an input is being located.
    let busy = q.busy.is_some()
        || q.loaded_in.is_none()
        || wb.guide.links.with_untracked(|l| l.locating.is_some());
    let name = table.name.clone();
    let row = || {
        if indent {
            view()
                .flex_row()
                .items_center()
                .w_full()
                .pl(px(FACT_LABEL))
                .gap(px(look::GAP_8))
        } else {
            view().w_full().items_start().gap(px(look::GAP_4))
        }
    };
    let words = |s: String| {
        let holder = view().min_w(px(0.0)).child(line(s, p.muted));
        if indent {
            holder.flex_1()
        } else {
            holder.w_full()
        }
    };
    if let Some(column) = table.labels.as_ref().and_then(Known::usable) {
        let wb = wb.clone();
        return row()
            .child(words(format!(
                "Plots name genes by the symbols in {column}."
            )))
            .child(small_button(
                "Use IDs Instead",
                Kind::Plain,
                !busy,
                move || wb.quick_use_ids(name.clone()),
            ));
    }
    let organism = q.card.organism.as_ref().and_then(Known::usable);
    let Some(package) = organism.and_then(|o| sandhill_proto::symbols_package(o)) else {
        return row().child(words(
            "Gene symbols need the organism: human or mouse.".into(),
        ));
    };
    let wb = wb.clone();
    row()
        .child(words(format!(
            "Add a symbol for each gene, from {package}."
        )))
        .child(small_button(
            "Add Gene Symbols",
            if indent { Kind::Primary } else { Kind::Plain },
            !busy,
            move || wb.quick_add_symbols(name.clone()),
        ))
}

fn factor_summary(q: &Quick, samples: &[String]) -> Option<(String, QuickFrom)> {
    let known = q.card.factors.as_ref()?;
    let matching: Vec<_> = known
        .usable()?
        .iter()
        .filter(|f| {
            f.assignments
                .iter()
                .any(|(sample, _)| samples.contains(sample))
        })
        .map(|f| format!("{} ({})", f.name, f.levels.len()))
        .collect();
    (!matching.is_empty()).then(|| (matching.join(", "), known.from))
}

/// One fact: its name, value and where it came from; a click opens its
/// choices under it.
fn fact(
    wb: &Workbench,
    q: &Quick,
    item: Item,
    label: &'static str,
    value: Option<(String, QuickFrom)>,
) -> View {
    let p = gp();
    let open = q.open == Some(item);
    let (value, from) = match value {
        Some((value, from)) => (value, Some(from)),
        None => ("Still needed".to_string(), None),
    };
    // Cutoffs nobody changed are Sandhill's defaults.
    let default_cutoffs = item == Item::Cutoffs && q.card.cutoffs == QuickCutoffs::default();
    let toggle = wb.clone();
    let row = view()
        .flex_row()
        .items_center()
        .min_h(px(look::row()))
        .px(px(look::GAP_4))
        .py(px(look::GAP_2))
        .gap(px(look::GAP_4))
        .rounded(px(look::CONTROL_RADIUS))
        .cursor_pointer()
        .hover(move |s| s.bg(p.ink(look::ROW_HOVER)))
        .on_press(move || toggle.quick_toggle(item))
        .child(line(label, p.muted).w(px(FACT_LABEL)).flex_shrink_0())
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .child(line(value, if from.is_some() { p.text } else { p.warn }))
                .child(from.map(|from| {
                    text(if default_cutoffs {
                        "default"
                    } else {
                        from_label(from)
                    })
                    .text_size(px(tiny()))
                    .text_color(p.faint)
                })),
        )
        .child(icon(
            if open {
                "chevron.down"
            } else {
                "chevron.right"
            },
            look::ICON,
            p.faint,
        ));
    let mut fact = view().child(row);
    if open {
        fact = fact.child(choices(wb, q, item));
    }
    fact
}

/// The choices under an opened fact.
fn choices(wb: &Workbench, q: &Quick, item: Item) -> View {
    let p = gp();
    let Some(table) = super::shown_table(q) else {
        return view();
    };
    let loaded = q.tables.iter().find(|t| t.name == table.name);
    let pills = |choices: Vec<(String, bool, Edit)>| {
        let mut row = view().flex_row().flex_wrap().gap(px(look::GAP_4));
        for (label, picked, edit) in choices {
            let wb = wb.clone();
            let edit = std::cell::RefCell::new(Some(edit));
            row = row.child(pill(&label, picked, move || {
                if let Some(edit) = edit.borrow_mut().take() {
                    wb.quick_edit(edit);
                }
            }));
        }
        row
    };
    let body: View = match item {
        Item::Kind => pills(
            [
                QuickTableKind::Results,
                QuickTableKind::Counts,
                QuickTableKind::Normalized,
                QuickTableKind::Enrichment,
                QuickTableKind::SampleSheet,
                QuickTableKind::Unknown,
            ]
            .into_iter()
            .map(|k| {
                (
                    kind_label(k).to_string(),
                    table.kind.value == k,
                    Edit::Kind(k),
                )
            })
            .collect(),
        ),
        Item::Gene
        | Item::Fc
        | Item::Padj
        | Item::Mean
        | Item::Term
        | Item::Count
        | Item::Ratio => {
            let current = match item {
                Item::Gene => &table.gene,
                Item::Fc => &table.fc,
                Item::Padj => &table.padj,
                Item::Mean => &table.mean,
                Item::Term => &table.term,
                Item::Count => &table.count,
                _ => &table.ratio,
            };
            let words = matches!(item, Item::Gene | Item::Term);
            let columns: Vec<(String, bool, Edit)> = loaded
                .map(|t| {
                    t.columns
                        .iter()
                        .filter(|c| {
                            item == Item::Ratio || (c.kind == QuickColumnKind::Number) != words
                        })
                        .map(|c| {
                            (
                                c.name.clone(),
                                current.as_ref().is_some_and(|k| k.value == c.name),
                                Edit::Column(item, c.name.clone()),
                            )
                        })
                        .collect()
                })
                .unwrap_or_default();
            pills(columns)
        }
        Item::Values => pills(
            [
                QuickValues::Counts,
                QuickValues::Normalized,
                QuickValues::Logged,
            ]
            .into_iter()
            .map(|v| {
                (
                    values_label(v).to_string(),
                    table.values.as_ref().is_some_and(|k| k.value == v),
                    Edit::Values(v),
                )
            })
            .collect(),
        ),
        Item::Organism => {
            let now = q.card.organism.as_ref().map(|o| o.value.as_str());
            pills(vec![
                (
                    "human".into(),
                    now == Some("human"),
                    Edit::Organism(Some("human".into())),
                ),
                (
                    "mouse".into(),
                    now == Some("mouse"),
                    Edit::Organism(Some("mouse".into())),
                ),
                (
                    "Other or not sure".into(),
                    now.is_none(),
                    Edit::Organism(None),
                ),
            ])
        }
        Item::Groups => sample_factors(wb, q, &table),
        Item::Comparison => {
            let names =
                colour_factor(&q.card, &table, None).map_or(&[][..], |f| f.levels.as_slice());
            let now = comparison(&q.card, &table).map(|c| &c.value);
            let ways: Vec<(String, bool, Edit)> = names
                .iter()
                .flat_map(|higher| {
                    names
                        .iter()
                        .filter(move |lower| *lower != higher)
                        .map(move |lower| {
                            (
                                format!("{higher} vs {lower}"),
                                now.is_some_and(|c| &c.higher == higher && &c.lower == lower),
                                Edit::Comparison(higher.clone(), lower.clone()),
                            )
                        })
                })
                .take(12)
                .collect();
            let mut body = view().gap(px(look::GAP_4)).child(line(
                "Which group is a positive fold change higher in?",
                p.muted,
            ));
            if !ways.is_empty() {
                body = body.child(pills(ways));
            }
            if let Some(inputs) = q.inputs {
                body = body.child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(look::GAP_4))
                        .child(line("Higher in", p.text))
                        .child(field(inputs.higher, placeholder::HIGHER).flex_1())
                        .child(line("than in", p.text))
                        .child(field(inputs.lower, placeholder::LOWER).flex_1()),
                );
            }
            let save = wb.clone();
            body.child(small_button("Save", Kind::Plain, true, move || {
                let higher = save.quick_input(|i| i.higher);
                let lower = save.quick_input(|i| i.lower);
                save.quick_edit(Edit::Comparison(higher, lower));
            }))
        }
        Item::Cutoffs => {
            let omnibus = table.differential.as_ref().is_some_and(|info| info.omnibus);
            let save = wb.clone();
            cutoffs_editor(wb, q, omnibus, false, move |cutoffs| {
                save.quick_edit(Edit::Cutoffs(cutoffs.padj, cutoffs.lfc))
            })
        }
    };
    view()
        .pl(px(look::GAP_8))
        .py(px(look::GAP_4))
        .items_start()
        .child(body)
}

/// The sample factors under "Sample factors": which factor each sample
/// is in. Your samples' table (T3) takes this place when it is wired in;
/// until then the factors are listed with Import a Sample Sheet….
fn sample_factors(wb: &Workbench, q: &Quick, table: &QuickCardTable) -> View {
    let p = gp();
    let samples = table
        .samples
        .as_ref()
        .and_then(Known::usable)
        .cloned()
        .unwrap_or_default();
    let busy = q.busy.is_some() || q.loaded_in.is_none();
    let mut list = view().gap(px(look::GAP_2));
    for factor in crate::quick::factors(&q.card) {
        let used: Vec<String> = factor
            .levels
            .iter()
            .map(|level| {
                let n = factor
                    .assignments
                    .iter()
                    .filter(|(s, l)| l == level && samples.contains(s))
                    .count();
                format!("{level} ({n})")
            })
            .collect();
        list = list.child(line(
            format!("{}: {}", factor.name, used.join(", ")),
            p.text,
        ));
    }
    let sheet = wb.clone();
    view()
        .gap(px(look::GAP_4))
        .items_start()
        .child(list)
        .child(small_button(
            "Import a Sample Sheet…",
            Kind::Plain,
            !busy,
            move || sheet.quick_import_sheet(),
        ))
}

/// The two cutoffs to type, and Save, which hands them to `save`
/// (Explore's card and the guided Changed genes step). An omnibus test has
/// only the adjusted p. A number that doesn't fit keeps the one now.
pub fn cutoffs_editor(
    wb: &Workbench,
    q: &Quick,
    omnibus: bool,
    busy: bool,
    save: impl Fn(QuickCutoffs) + 'static,
) -> View {
    let p = gp();
    let mut editor = view().gap(px(look::GAP_4)).items_start();
    if let Some(inputs) = q.inputs {
        let mut row = view()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(look::GAP_4))
            .child(line("Adjusted p below", p.text))
            .child(field(inputs.padj, placeholder::PADJ).w(px(GUIDE_NUMBER_FIELD)));
        if !omnibus {
            row = row
                .child(line("|log2 fold change| above", p.text))
                .child(field(inputs.lfc, placeholder::LFC).w(px(GUIDE_NUMBER_FIELD)));
        }
        editor = editor.child(row);
    }
    let wb = wb.clone();
    editor.child(small_button("Save", Kind::Plain, !busy, move || {
        let now = wb
            .with_quick_untracked(|q| q.card.cutoffs)
            .unwrap_or_default();
        let padj = wb
            .quick_input(|i| i.padj)
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|v| *v > 0. && *v <= 1.)
            .unwrap_or(now.padj);
        let lfc = if omnibus {
            now.lfc
        } else {
            wb.quick_input(|i| i.lfc)
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|v| *v >= 0.)
                .unwrap_or(now.lfc)
        };
        save(QuickCutoffs { padj, lfc });
    }))
}

/// "Suggested by AI": each suggestion with Accept, and Accept All.
pub(crate) fn suggestions(wb: &Workbench, q: &Quick) -> Option<View> {
    let p = gp();
    let suggestions = crate::agents::quick::suggestions(&q.card);
    if suggestions.is_empty() {
        return None;
    }
    let mut list = view().gap(px(look::GAP_4));
    for suggestion in suggestions {
        let table_name = suggestion.table.map(str::to_string);
        let field = suggestion.field;
        let table = suggestion
            .table
            .and_then(|name| q.card.tables.iter().find(|t| t.name == name));
        let label = table.map_or_else(
            || suggestion.label.to_string(),
            |table| match &table.sheet {
                Some(sheet) => format!("{} · {sheet}: {}", table.file, suggestion.label),
                None => format!("{}: {}", table.file, suggestion.label),
            },
        );
        let wb = wb.clone();
        list = list.child(
            view()
                .flex_row()
                .items_start()
                .gap(px(look::GAP_4))
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .child(line(label, p.muted))
                        .child(line(suggestion.value, p.text)),
                )
                .child(small_button("Accept", Kind::Plain, true, move || {
                    crate::agents::quick::quick_accept(&wb, Some((table_name.clone(), field)))
                })),
        );
    }
    let all = wb.clone();
    Some(
        view()
            .gap(px(look::GAP_4))
            .p(px(look::GAP_8))
            .w_full()
            .rounded(px(look::CONTROL_RADIUS))
            .bg(p.ink(look::ROW_HOVER))
            .child(line("Suggested by AI", p.text).font_weight(FontWeight::SEMIBOLD))
            .child(list)
            .child(small_button("Accept All", Kind::Plain, true, move || {
                crate::agents::quick::quick_accept(&all, None)
            })),
    )
}
