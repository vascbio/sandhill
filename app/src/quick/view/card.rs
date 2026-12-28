//! What we know: the facts about the table picked and the session's own,
//! each opening to its choices (`render_quick_card`, `fact`,
//! `render_choices` in `app/src/view/quick.rs`), gene symbols, the
//! cutoffs, and the AI's suggestions.

use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_proto::{
    GuidedAnalysis, Known, QuickCardTable, QuickColumn, QuickColumnKind, QuickCutoffs, QuickFrom,
    QuickTableKind, QuickValues,
};

use super::{FACT_LABEL, GUIDE_NUMBER_FIELD, field, gp, line, pill, small_button};
use crate::icons::icon;
use crate::look;
use crate::quick::{
    Edit, Item, Quick, colour_factor, comparison, from_label, ids_label, kind_label, placeholder,
    values_label,
};
use crate::welcome::widgets::Kind;
use crate::workbench::Workbench;

/// The first column of Sandhill's ATAC-seq region tables
/// (`results/peaks/region_counts.tsv` and the results made from it).
const REGION_ID: &str = "region_id";
/// Where each region falls, a column Nearby genes adds to them.
const PLACE: &str = "place";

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
    // A table a Guide's Explore This Table opened says so (Q1150).
    let guide = table
        .measure
        .as_ref()
        .and_then(|m| m.from_guide.as_ref())
        .filter(|_| table.measure.as_ref().is_some_and(|m| m.several.is_some()));
    if let Some(g) = guide {
        card = card.child(fact_said(
            wb,
            q,
            Item::Kind,
            "Table",
            Some((
                "Measurements by group, a column for each measure".to_string(),
                format!("from the {} Guide", g.guide),
            )),
        ));
    } else {
        card = card.child(fact(
            wb,
            q,
            Item::Kind,
            "Table",
            table.kind.usable().map(|_| {
                // Several measures say so (`p1b-measures-table`).
                match table.measure.as_ref() {
                    Some(m) if m.several.is_some() => (
                        "Measurements by group, a column for each measure".to_string(),
                        QuickFrom::Found,
                    ),
                    Some(m) if m.two_way.is_some() => {
                        ("Two things varied".to_string(), QuickFrom::Found)
                    }
                    // Time to an event and counts (phase 4): picked, or
                    // read from the table.
                    Some(m) if m.survival.is_some() => (
                        "Time to an event".to_string(),
                        if m.survival.as_ref().is_some_and(|s| s.picked) {
                            QuickFrom::Told
                        } else {
                            QuickFrom::Found
                        },
                    ),
                    // Counts, or what the numbers are guessed or said
                    // when the table could be either (Q1212).
                    Some(m) if m.counts.is_some() => (
                        "Counts".to_string(),
                        if m.counts.as_ref().is_some_and(|c| c.picked) {
                            QuickFrom::Told
                        } else {
                            m.numbers.as_ref().map_or(QuickFrom::Found, |k| k.from)
                        },
                    ),
                    // X and Y (phase 3): picked, or read from the table.
                    Some(m) if m.xy.is_some() => (
                        "X and Y".to_string(),
                        if m.xy.as_ref().is_some_and(|x| x.picked) {
                            QuickFrom::Told
                        } else {
                            QuickFrom::Found
                        },
                    ),
                    // Groups side by side picked, or measurements guessed
                    // or said of a table that could be counts (Q1212).
                    Some(m) if m.groups_picked => {
                        ("Measurements by group".to_string(), QuickFrom::Told)
                    }
                    Some(m) if m.numbers.is_some() => (
                        "Measurements by group".to_string(),
                        m.numbers.as_ref().map_or(QuickFrom::Found, |k| k.from),
                    ),
                    _ => (kind_label(kind).to_string(), table.kind.from),
                }
            }),
        ));
    }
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
            let higher_in = comparison_words(q.analysis.as_ref(), columns(q, table))
                .1
                .to_lowercase();
            let positive = comparison(&q.card, table)
                .filter(|c| c.usable().is_some())
                .map(|c| {
                    (
                        format!("{higher_in} {} than in {}", c.value.higher, c.value.lower),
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
        QuickTableKind::Measurements => {
            if let Some(m) = &table.measure {
                card = measure_facts(wb, q, m, card);
            }
            return card;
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
    // Cutoffs nobody changed are Sandhill's defaults.
    let default_cutoffs = item == Item::Cutoffs && q.card.cutoffs == QuickCutoffs::default();
    let value = value.map(|(value, from)| {
        let said = if default_cutoffs {
            "default"
        } else {
            from_label(from)
        };
        (value, said.to_string())
    });
    fact_said(wb, q, item, label, value)
}

/// What is compared: each group with the control, which its row changes, or
/// what Change… says where no group is one (`chosen`: who said so).
fn compare_fact(
    wb: &Workbench,
    q: &Quick,
    m: &sandhill_proto::MeasureFacts,
    groups: &[String],
    from: String,
    chosen: &str,
) -> Option<View> {
    use crate::quick::measure::{spec, words};
    if spec::needs_control(m) {
        let control = Some((spec::control(m, groups)?, from));
        return Some(fact_said(wb, q, Item::Control, "Compare with", control));
    }
    let what = words::compared(m, groups).map(|what| (what, chosen.to_string()));
    Some(fact_said(wb, q, Item::Control, "Compare", what))
}

/// One fact with where it came from in words of its own ("found in the
/// table: the first column").
fn fact_said(
    wb: &Workbench,
    q: &Quick,
    item: Item,
    label: &'static str,
    value: Option<(String, String)>,
) -> View {
    let p = gp();
    let open = q.open == Some(item);
    let (value, from) = match value {
        Some((value, from)) => (value, Some(from)),
        None => ("Still needed".to_string(), None),
    };
    let toggle = wb.clone();
    let row = view()
        .flex_row()
        .items_center()
        .min_h(move || px(look::row()))
        .px(px(look::GAP_4))
        .py(px(look::GAP_2))
        .gap(px(look::GAP_4))
        .rounded(px(look::CONTROL_RADIUS))
        .hover(move |s| s.bg(p.ink(look::ROW_HOVER)))
        .on_press(move || toggle.quick_toggle(item))
        .child(line(label, p.muted).w(px(FACT_LABEL)).flex_shrink_0())
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .child(line(value, if from.is_some() { p.text } else { p.warn }))
                .child(from.map(|from| {
                    text(from)
                        .text_size(move || px(look::caption()))
                        .text_color(p.faint)
                })),
        )
        .child(icon(
            if open {
                "chevron.down"
            } else {
                "chevron.right"
            },
            look::icon_small,
            p.muted,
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
        // A typed table's layout (phases 3 to 5): every layout can be
        // picked, Groups side by side always (Q1212); the one read from the
        // table says why, and a picked one what it makes of the table.
        Item::Kind
            if table
                .measure
                .as_ref()
                .is_some_and(|m| m.typed && m.two_way.is_none()) =>
        {
            use crate::quick::measure::layouts::{self, Layout};
            let m = table.measure.as_ref().expect("checked above");
            let grid = q.measure.as_ref().map(|(_, ui)| ui.grid.get_untracked());
            let read = match (m.xy.as_ref(), m.survival.as_ref(), m.counts.as_ref()) {
                (Some(x), _, _) if !x.picked => {
                    Some("Read from the table: X goes one way down the first column, so it is X and Y.".to_string())
                }
                (_, Some(s), _) if !s.picked => Some(
                    "Read from the table: a time and whether the event happened, one row a person, so it is time to an event."
                        .to_string(),
                ),
                (_, _, Some(c)) if !c.picked && m.numbers.as_ref().is_none_or(|k| k.from == QuickFrom::Found) => Some(
                    "Read from the table: whole numbers, words naming the rows and the columns, so it is counts.".to_string(),
                ),
                _ if m.groups_picked => grid.as_ref().map(|g| {
                    match crate::quick::measure::spec::turn(m, g) {
                        crate::quick::measure::spec::Turn::Rows => {
                            "You said: groups side by side. Each row is a group, its repeats the samples.".to_string()
                        }
                        crate::quick::measure::spec::Turn::Times => {
                            "You said: groups side by side. The times are compared by group; the people still followed are miscounted, which time to an event does not do.".to_string()
                        }
                        crate::quick::measure::spec::Turn::Columns => {
                            "You said: groups side by side, each column a group.".to_string()
                        }
                    }
                }),
                _ if m.numbers.as_ref().is_some_and(|k| k.from == QuickFrom::Suggested) => Some(
                    "Whole numbers with rows named in words can be measurements or counts: answer under the table.".to_string(),
                ),
                _ => None,
            };
            let (a, b, c, d) = (wb.clone(), wb.clone(), wb.clone(), wb.clone());
            // These two where the table was that, or fits it.
            let on = layouts::of(m);
            let fits = |l: Layout| grid.as_ref().is_some_and(|g| layouts::fits(m, g, l));
            let several = fits(Layout::Several).then(|| {
                let wb = wb.clone();
                pill("Several measures", on == Layout::Several, move || {
                    wb.measure_several_layout()
                })
            });
            let two = fits(Layout::TwoWay).then(|| {
                let wb = wb.clone();
                pill("Two things varied", false, move || {
                    wb.measure_two_way_layout()
                })
            });
            view()
                .gap(px(look::GAP_4))
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .gap(px(look::GAP_4))
                        .child(pill(
                            "Groups side by side",
                            on == Layout::Groups,
                            move || a.measure_groups_layout(),
                        ))
                        .child(several)
                        .child(two)
                        .child(pill("X and Y", on == Layout::Xy, move || {
                            b.measure_xy_layout()
                        }))
                        .child(pill(
                            "Time to an event",
                            on == Layout::Survival,
                            move || c.measure_survival_layout(),
                        ))
                        .child(pill("Counts", on == Layout::Counts, move || {
                            d.measure_counts_layout()
                        })),
                )
                .child(read.map(|r| line(r, p.muted)))
        }
        Item::Kind if table.measure.as_ref().is_some_and(|m| m.typed) => view().child(line(
            "Typed in Sandhill: one column for each group, one row for each sample or experiment.",
            p.muted,
        )),
        Item::Kind => pills(
            [
                QuickTableKind::Results,
                QuickTableKind::Counts,
                QuickTableKind::Normalized,
                QuickTableKind::Enrichment,
                QuickTableKind::SampleSheet,
                QuickTableKind::Measurements,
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
        Item::Groups if table.measure.is_some() => view().child(line(
            "The groups are the names over the table's columns: type there to rename one.",
            p.muted,
        )),
        Item::Groups => crate::quick::samples::view::sample_factors(wb, q, &table),
        Item::OneRow | Item::Control | Item::Measured | Item::CompareAs | Item::Matched => {
            measure_choices(wb, q, &table, item)
        }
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
            let (question, higher_in) = comparison_words(q.analysis.as_ref(), columns(q, &table));
            let mut body = view().gap(px(look::GAP_4)).child(line(question, p.muted));
            if !ways.is_empty() {
                body = body.child(pills(ways));
            }
            if let Some(inputs) = q.inputs {
                body = body.child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(look::GAP_4))
                        .child(line(higher_in, p.text))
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
        // Find Enriched Pathways' cutoffs open in its own form, not on a
        // table's card.
        Item::PathwayCutoffs => view(),
    };
    view()
        .pl(px(look::GAP_8))
        .py(px(look::GAP_4))
        .items_start()
        .child(body)
}

/// The comparison's question and its first word: a Bulk ATAC-seq
/// analysis compares how open regions are, as its plots say ("More open
/// in R1881"), so its question says so too; so does a table of Sandhill's
/// ATAC-seq regions explored on its own: one with both a `region_id` and a
/// `place` column, which only Nearby genes writes. Another table that names
/// regions by `region_id` (ChIP-seq or methylation results) says "higher".
fn comparison_words(
    analysis: Option<&GuidedAnalysis>,
    columns: &[QuickColumn],
) -> (&'static str, &'static str) {
    let has = |name: &str| columns.iter().any(|column| column.name == name);
    let regions = has(REGION_ID) && has(PLACE);
    if regions || analysis.is_some_and(crate::quick::guided::atac_steps::is_atac) {
        (
            "Which group is a positive fold change more open in?",
            "More open in",
        )
    } else {
        (
            "Which group is a positive fold change higher in?",
            "Higher in",
        )
    }
}

/// The columns of the loaded table `table` describes, when it is loaded.
fn columns<'a>(q: &'a Quick, table: &QuickCardTable) -> &'a [QuickColumn] {
    q.tables
        .iter()
        .find(|loaded| loaded.name == table.name)
        .map_or(&[], |loaded| loaded.columns.as_slice())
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
        let padj = wb.quick_input(|i| i.padj);
        let lfc = wb.quick_input(|i| i.lfc);
        save(typed_cutoffs(&padj, &lfc, now, omnibus));
    }))
}

/// The cutoffs typed: an adjusted p above 0 and at most 1, and a log2 fold
/// change of 0 or more (none for an omnibus test), each a real number:
/// JSON writes infinity and NaN as null, which the daemon can't read.
/// Anything else keeps the cutoff as it was.
pub(in crate::quick) fn typed_cutoffs(
    padj: &str,
    lfc: &str,
    now: QuickCutoffs,
    omnibus: bool,
) -> QuickCutoffs {
    let number = |text: &str| text.trim().parse::<f64>().ok().filter(|v| v.is_finite());
    QuickCutoffs {
        padj: number(padj)
            .filter(|v| *v > 0. && *v <= 1.)
            .unwrap_or(now.padj),
        lfc: if omnibus {
            now.lfc
        } else {
            number(lfc).filter(|v| *v >= 0.).unwrap_or(now.lfc)
        },
    }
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

// ---- A table of measurements ----------------------------------------------------

/// A choice under a fact: its words, whether it is picked, what it does.
type Choice = (String, bool, Rc<dyn Fn()>);

/// What we know for a table of measurements (`table`, `p1-*`): its groups
/// (the columns), what one row is (asked always, a guess marked), the
/// group the others are compared with, what was measured and its unit,
/// and ratios when chosen.
fn measure_facts(wb: &Workbench, q: &Quick, m: &sandhill_proto::MeasureFacts, card: View) -> View {
    use crate::quick::measure::words;
    let groups = m.groups.value.clone();
    let known = !groups.is_empty();
    let several = m.several.as_ref();
    // Groups side by side picked on a table shaped another way (phase 5).
    let turned = m
        .groups_picked
        .then(|| {
            q.measure.as_ref().map(|(_, ui)| {
                ui.grid
                    .with_untracked(|g| crate::quick::measure::spec::turn(m, g))
            })
        })
        .flatten();
    // Opened by a Guide's Explore This Table (`p2-explore-from-guide`,
    // Q1150): the design is the Guide's, and each fact says so.
    if let (Some(g), Some(s)) = (m.from_guide.as_ref(), several) {
        let from = format!("from the {} Guide", g.guide);
        let said = |detail: &str| {
            if detail.is_empty() {
                from.clone()
            } else {
                format!("{from}: {detail}")
            }
        };
        let mut card = card
            .child(fact_said(
                wb,
                q,
                Item::Groups,
                "Groups",
                known.then(|| (groups.join(", "), said(&g.groups_from))),
            ))
            .child(fact_said(
                wb,
                q,
                Item::Groups,
                "Measures",
                Some((s.measures.join(", "), said(&g.measures_from))),
            ))
            .child(fact_said(
                wb,
                q,
                Item::OneRow,
                "One row is",
                m.one_row_is.as_ref().map(|k| {
                    (
                        match (k.value, s.block_column.as_ref()) {
                            (sandhill_proto::OneRowIs::Experiment, Some(b)) => {
                                format!("One sample; {b} says which experiment")
                            }
                            _ => "A separate sample each time".to_string(),
                        },
                        said(if s.block_column.is_some() {
                            ""
                        } else {
                            "no blocks"
                        }),
                    )
                }),
            ));
        if known {
            card = card.children(compare_fact(wb, q, m, &groups, from.clone(), &from));
        }
        card = card.child(fact_said(
            wb,
            q,
            Item::Measured,
            "Values",
            words::values_label(m).map(|v| (v, from.clone())),
        ));
        return card.child(fact_said(
            wb,
            q,
            Item::CompareAs,
            "Compare as",
            Some((
                match m.compare_as {
                    sandhill_proto::CompareAs::Ratios => "Ratios".to_string(),
                    sandhill_proto::CompareAs::Differences => {
                        "Differences, as measured".to_string()
                    }
                },
                from,
            )),
        ));
    }
    // X and Y (`p3-xy-table`, `p3-line`, `p3-standard-curve`): X and
    // what it is, Y, the series, what each repeat (or one row) is, a
    // standard curve's samples and dilution, and the curve.
    if let Some(x) = m.xy.as_ref() {
        return xy_facts(wb, q, m, x, card);
    }
    // Time to an event and counts (`p4-survival-table`, `p4-counts-table`).
    if let Some(s) = m.survival.as_ref() {
        return survival_facts(wb, q, m, s, card);
    }
    if let Some(c) = m.counts.as_ref() {
        return counts_facts(wb, q, m, c, card);
    }
    // Two things varied (`p2-two-way-table`): the rows' and the columns'
    // things, and what each repeat is.
    if let Some(tw) = m.two_way.as_ref() {
        let mut card = card
            .child(fact_said(
                wb,
                q,
                Item::Groups,
                "Rows",
                Some((
                    format!("{}: {}", tw.row_name, tw.rows.join(", ")),
                    "found in the table: the rows’ names".into(),
                )),
            ))
            .child(fact_said(
                wb,
                q,
                Item::Groups,
                "Columns",
                known.then(|| {
                    (
                        format!("{}: {}", tw.column_name, groups.join(", ")),
                        "found in the table: the names over the columns".into(),
                    )
                }),
            ))
            .child(fact(
                wb,
                q,
                Item::OneRow,
                "Each repeat is",
                tw.repeat_is
                    .as_ref()
                    .map(|k| (k.value.label().to_string(), k.from)),
            ));
        if known {
            let from = words::control_from(m, &groups).to_string();
            card = card.children(compare_fact(wb, q, m, &groups, from, "you said"));
        }
        card = card.child(fact(
            wb,
            q,
            Item::Measured,
            "Values",
            words::values_label(m).map(|v| (v, QuickFrom::Told)),
        ));
        if m.compare_as == sandhill_proto::CompareAs::Ratios {
            card = card.child(fact(
                wb,
                q,
                Item::CompareAs,
                "Compare as",
                Some(("Ratios".to_string(), QuickFrom::Told)),
            ));
        }
        return card;
    }
    let mut card = card.child(fact_said(
        wb,
        q,
        Item::Groups,
        "Groups",
        known.then(|| {
            (
                groups.join(", "),
                match (several, turned) {
                    (Some(s), _) => format!("found in the table: the column {}", s.group_column),
                    // Read turned or by group (phase 5).
                    (None, Some(crate::quick::measure::spec::Turn::Rows)) => {
                        "found in the table: each row’s first cell".to_string()
                    }
                    (None, Some(crate::quick::measure::spec::Turn::Times)) => {
                        "found in the table: the column of words, one person a row".to_string()
                    }
                    (None, _) => "found in the table: the columns".to_string(),
                },
            )
        }),
    ));
    if let Some(s) = several {
        card = card.child(fact_said(
            wb,
            q,
            Item::Groups,
            "Measures",
            Some((
                s.measures.join(", "),
                "found in the table: the columns of numbers".to_string(),
            )),
        ));
    }
    // Several measures say it by the experiment's column (`p1b`).
    let one_row = m.one_row_is.as_ref().map(|k| {
        let said = match (several.and_then(|s| s.block_column.as_ref()), k.value) {
            (Some(b), sandhill_proto::OneRowIs::Experiment) => {
                format!("One sample; {b} says which experiment")
            }
            (Some(_), sandhill_proto::OneRowIs::Sample) => {
                "A separate sample each time".to_string()
            }
            _ => k.value.label().to_string(),
        };
        (said, k.from)
    });
    card = card.child(fact(wb, q, Item::OneRow, "One row is", one_row));
    if known {
        let from = match several {
            Some(s) => crate::quick::measure::several::control_from(m, &groups, s),
            None => words::control_from(m, &groups).to_string(),
        };
        card = card.children(compare_fact(wb, q, m, &groups, from, "you said"));
    }
    card = card.child(fact(
        wb,
        q,
        Item::Measured,
        "Values",
        words::values_label(m).map(|v| (v, QuickFrom::Told)),
    ));
    if m.compare_as == sandhill_proto::CompareAs::Ratios {
        card = card.child(fact(
            wb,
            q,
            Item::CompareAs,
            "Compare as",
            Some(("Ratios".to_string(), QuickFrom::Told)),
        ));
    }
    card
}

fn survival_facts(
    wb: &Workbench,
    q: &Quick,
    m: &sandhill_proto::MeasureFacts,
    s: &sandhill_proto::SurvivalFacts,
    card: View,
) -> View {
    use crate::quick::measure::survival as model;
    let grid = q.measure.as_ref().map(|(_, ui)| ui.grid.get_untracked());
    let shape = grid.as_ref().and_then(|g| model::shape(g, s.picked));
    let w = model::event_words(&s.event_name);
    let time_said = match (shape.as_ref().map(|sh| sh.time), grid.as_ref()) {
        (Some(0), _) => "found in the table: the rows’ first column".to_string(),
        // A Pair column may come first (phase 5): the time by its name.
        (Some(c), Some(g)) if s.strata_column.is_some() => {
            format!("found in the table: the column {}", model::heading(g, c))
        }
        (Some(_), _) => "found in the table: the first column of numbers".to_string(),
        (None, _) => "found in the table".to_string(),
    };
    let mut card = card.child(fact_said(
        wb,
        q,
        Item::Groups,
        "Time",
        shape.as_ref().map(|_| {
            (
                if s.time_unit.is_empty() || s.time_name.to_lowercase().contains(&s.time_unit) {
                    s.time_name.clone()
                } else {
                    format!("{}, {}", s.time_name, s.time_unit)
                },
                time_said,
            )
        }),
    ));
    let values = match (grid.as_ref(), shape.as_ref()) {
        (Some(g), Some(sh)) => model::event_values(g, sh),
        _ => Vec::new(),
    };
    card = card.child(fact(
        wb,
        q,
        Item::OneRow,
        "Event",
        s.event_value.as_ref().map(|k| {
            let other = model::other_value(&values, &k.value);
            let tick = w
                .without
                .strip_prefix("were ")
                .or_else(|| w.without.strip_prefix("had "))
                .unwrap_or(&w.without)
                .to_string();
            (
                format!(
                    "{}: {} = {}, {other} = {tick} when last seen",
                    s.event_name, k.value, w.happened
                ),
                k.from,
            )
        }),
    ));
    let groups = m.groups.value.clone();
    if !groups.is_empty() {
        let head = match (grid.as_ref(), shape.as_ref().and_then(|sh| sh.group)) {
            (Some(g), Some(c)) => model::heading(g, c),
            _ => String::new(),
        };
        card = card.child(fact_said(
            wb,
            q,
            Item::Groups,
            "Groups",
            Some((
                if head.is_empty() {
                    groups.join(", ")
                } else {
                    format!("{head}: {}", groups.join(", "))
                },
                match shape.as_ref().map(|sh| sh.layout) {
                    Some(sandhill_proto::SurvivalLayout::Prism) => {
                        "found in the table: a column for each, Prism’s layout".to_string()
                    }
                    _ => "found in the table: the column of words".to_string(),
                },
            )),
        ));
    }
    // Matched by (Q1213): the column that says the pair or block, found
    // or picked; none says so when nothing was found.
    if let (Some(g), Some(sh)) = (grid.as_ref(), shape.as_ref())
        && sh.layout == sandhill_proto::SurvivalLayout::Rows
    {
        let said = match (s.strata_column, sh.group) {
            (Some(c), Some(gc)) => {
                let head = model::heading(g, c);
                let (n, pairs) = model::strata_count(g, c, gc);
                let group_head = model::heading(g, gc).to_lowercase();
                let each = if group_head.is_empty() {
                    "group".to_string()
                } else {
                    group_head
                };
                let value = if pairs {
                    format!("{head}: {n} pairs, one person on each {each}")
                } else {
                    format!("{head}: {n} blocks, each holding more than one {each}")
                };
                let from = if s.strata_told {
                    "you said".to_string()
                } else if pairs {
                    format!(
                        "found in the table: the column named {head}, each value twice, once in each group"
                    )
                } else {
                    format!(
                        "found in the table: the column named {head}, each value holding more than one group"
                    )
                };
                (value, from)
            }
            _ => (
                "Not matched".to_string(),
                if s.strata_told {
                    "you said".to_string()
                } else {
                    "found in the table: no column says a pair or block".to_string()
                },
            ),
        };
        card = card.child(fact_said(wb, q, Item::Matched, "Matched by", Some(said)));
    }
    card.child(fact_said(
        wb,
        q,
        Item::Groups,
        "One row is",
        Some((
            "One person".to_string(),
            "found in the table: one time and one group a row".to_string(),
        )),
    ))
}

fn counts_facts(
    wb: &Workbench,
    q: &Quick,
    m: &sandhill_proto::MeasureFacts,
    c: &sandhill_proto::CountsFacts,
    card: View,
) -> View {
    use crate::quick::measure::counts as model;
    use crate::quick::measure::words::{self, ControlFrom};
    use sandhill_proto::CountIs;
    let grid = q.measure.as_ref().map(|(_, ui)| ui.grid.get_untracked());
    let names = grid
        .as_ref()
        .and_then(|g| model::shape(g, c.picked).map(|sh| model::names(g, &sh)));
    let Some((rows, cols)) = names else {
        return card;
    };
    let lower = |v: &[String]| {
        v.iter()
            .map(|s| model::in_sentence(s))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let short_rows: Vec<String> = if c.rows_name.is_empty() {
        rows.clone()
    } else {
        rows.iter()
            .map(|r| {
                r.strip_prefix(&format!("{} ", c.rows_name))
                    .unwrap_or(r)
                    .to_string()
            })
            .collect()
    };
    let table_name = q
        .shown
        .as_ref()
        .map(|n| model::columns_name(&format!("tables/{n}.tsv")))
        .filter(|n| {
            let (n, r) = (n.to_lowercase(), c.rows_name.to_lowercase());
            r.is_empty() || (n != r && n != crate::quick::measure::words::lower_plural(&r))
        })
        .unwrap_or_default();
    let mut card = card
        .child(fact_said(
            wb,
            q,
            Item::Groups,
            "Rows",
            Some((
                if c.rows_name.is_empty() {
                    rows.join(", ")
                } else {
                    format!("{}: {}", c.rows_name, short_rows.join(", "))
                },
                "found in the table: the rows’ names".to_string(),
            )),
        ))
        .child(fact_said(
            wb,
            q,
            Item::Groups,
            "Columns",
            Some((
                if table_name.is_empty() {
                    cols.join(", ")
                } else {
                    format!("{table_name}: {}", lower(&cols))
                },
                "found in the table: the names over the columns".to_string(),
            )),
        ))
        .child(fact(
            wb,
            q,
            Item::OneRow,
            "Each count is",
            c.each_is.as_ref().map(|k| {
                (
                    match k.value {
                        CountIs::Person => "A separate person or sample".to_string(),
                        CountIs::Cells => "Cells, fields or wells from a few samples".to_string(),
                    },
                    k.from,
                )
            }),
        ));
    // Counts of cells are tested as samples' shares: nothing is compared
    // with a row of them.
    let cells = c
        .each_is
        .as_ref()
        .is_some_and(|k| k.value == CountIs::Cells && k.from == QuickFrom::Told);
    if let Some(what) = model::compared(c, rows.len()).filter(|_| !cells) {
        let from = match c.three {
            Some(_) => "you said",
            None => "suggested: the table has three rows or more",
        };
        card = card.child(fact_said(
            wb,
            q,
            Item::Control,
            "Compare",
            Some((what, from.into())),
        ));
    } else if let Some((control, from)) =
        words::control_is(m, &rows).filter(|_| !cells && cols.len() == 2)
    {
        let named = model::says_control(&control);
        card = card.child(fact_said(
            wb,
            q,
            Item::Control,
            "Compare with",
            Some((
                control,
                match from {
                    ControlFrom::First if named => {
                        "found in the table: the first row, named as the one to compare with"
                    }
                    ControlFrom::First => "found in the table: the first row",
                    _ => words::control_from(m, &rows),
                }
                .into(),
            )),
        ));
    }
    card.child(fact(
        wb,
        q,
        Item::Measured,
        "Counted",
        // Typed, else "Samples", suggested: it only names them in the words.
        Some(m.values_name.as_ref().map_or_else(
            || ("Samples".to_string(), QuickFrom::Suggested),
            |v| (v.value.clone(), QuickFrom::Told),
        )),
    ))
}

fn xy_facts(
    wb: &Workbench,
    q: &Quick,
    m: &sandhill_proto::MeasureFacts,
    x: &sandhill_proto::XyFacts,
    card: View,
) -> View {
    use crate::quick::measure::{words, xy};
    use sandhill_proto::{XIs, XyKind};
    let grid = q.measure.as_ref().map(|(_, ui)| ui.grid.get_untracked());
    let counts = grid
        .as_ref()
        .and_then(|g| xy::counts(g, m))
        .unwrap_or_default();
    let x_is = x.x_is.as_ref().map(|k| k.value);
    let what = match x_is {
        Some(XIs::Dose) => "a dose",
        Some(XIs::Time) => "a time",
        Some(XIs::Standard) => "standards",
        Some(XIs::Measure) | None => "a measure",
    };
    // "Minutes after actinomycin D" says its unit already.
    let says_unit = ["minute", "hour", "day"]
        .iter()
        .any(|w| x.x_name.to_lowercase().contains(w));
    let named = if x.x_unit.is_empty() || says_unit {
        x.x_name.clone()
    } else {
        format!("{}, {}", x.x_name, x.x_unit)
    };
    let mut card = card
        .child(fact_said(
            wb,
            q,
            Item::Groups,
            "X",
            (!x.x_name.is_empty()).then(|| {
                (
                    format!("{named}: {what}"),
                    "found in the table: the first column".to_string(),
                )
            }),
        ))
        .child(fact(
            wb,
            q,
            Item::Measured,
            "Y",
            words::values_label(m).map(|v| (v, QuickFrom::Told)),
        ));
    if counts.series.len() > 1 {
        card = card.child(fact_said(
            wb,
            q,
            Item::Groups,
            "Series",
            Some((
                if x.series_name.is_empty() {
                    counts.series.join(", ")
                } else {
                    format!("{}: {}", x.series_name, counts.series.join(", "))
                },
                "found in the table: the names over the columns".to_string(),
            )),
        ));
    }
    if x.kind == XyKind::Line {
        let (row, _) = grid.as_ref().map(xy::row_words).unwrap_or_default();
        card = card.child(fact(
            wb,
            q,
            Item::OneRow,
            "One row is",
            m.one_row_is.as_ref().map(|k| {
                (
                    match k.value {
                        sandhill_proto::OneRowIs::Repeat => "The same one again".to_string(),
                        _ => crate::quick::guided::reads::pipeline::words::capital(
                            &sandhill_proto::with_article(&row),
                        ),
                    },
                    k.from,
                )
            }),
        ));
    } else {
        card = card.child(fact(
            wb,
            q,
            Item::OneRow,
            "Each repeat is",
            x.repeat_is.as_ref().map(|k| {
                (
                    xy::repeat_label(k.value, x.kind, &counts.series, &x.series_name),
                    k.from,
                )
            }),
        ));
    }
    if x.kind == XyKind::Standard {
        card = card
            .child(fact_said(
                wb,
                q,
                Item::Groups,
                "Unknowns",
                Some((
                    format!(
                        "{} with no {}: read off",
                        words::plural(counts.unknowns, "row", "rows"),
                        x.x_name
                    ),
                    "found in the table: no X".to_string(),
                )),
            ))
            .child(fact_said(
                wb,
                q,
                Item::Groups,
                "Diluted",
                Some(match x.dilution.filter(|d| *d != 1.0) {
                    Some(d) => (format!("{} times", words::num(d)), "you said".to_string()),
                    None => ("Not diluted".to_string(), "Change… sets it".to_string()),
                }),
            ));
    }
    let curve = xy::curve(m);
    card.child(fact_said(
        wb,
        q,
        Item::Groups,
        "Curve",
        curve.map(|c| {
            (
                c.label().to_string(),
                if x.curve.as_ref().is_some_and(|k| k.from == QuickFrom::Told) {
                    "you said".to_string()
                } else {
                    xy::curve_why(x_is.unwrap_or(XIs::Measure), x.kind).to_string()
                },
            )
        }),
    ))
}

/// The choices under a measurements fact.
fn measure_choices(wb: &Workbench, q: &Quick, table: &QuickCardTable, item: Item) -> View {
    use sandhill_proto::{CompareAs, OneRowIs};
    let p = gp();
    let Some(m) = &table.measure else {
        return view();
    };
    let pills = |choices: Vec<Choice>| {
        let mut row = view().flex_row().flex_wrap().gap(px(look::GAP_4));
        for (label, picked, act) in choices {
            row = row.child(pill(&label, picked, move || act()));
        }
        row
    };
    match item {
        // X and Y: what each repeat is (a line's one row: below).
        Item::OneRow
            if m.xy
                .as_ref()
                .is_some_and(|x| x.kind != sandhill_proto::XyKind::Line) =>
        {
            use sandhill_proto::{XyKind, XyRepeat};
            let x = m.xy.as_ref().expect("checked above");
            let now = crate::quick::measure::xy::repeat_is(m);
            let series = q
                .measure
                .as_ref()
                .and_then(|(_, ui)| {
                    ui.grid
                        .with_untracked(|g| crate::quick::measure::xy::counts(g, m))
                })
                .unwrap_or_default()
                .series;
            let answers: &[XyRepeat] = if x.kind == XyKind::Standard {
                &[XyRepeat::Wells, XyRepeat::Separate]
            } else {
                &[XyRepeat::Experiment, XyRepeat::Separate, XyRepeat::Wells]
            };
            pills(
                answers
                    .iter()
                    .map(|&answer| {
                        let wb = wb.clone();
                        (
                            crate::quick::measure::xy::repeat_label(
                                answer,
                                x.kind,
                                &series,
                                &x.series_name,
                            ),
                            now == Some(answer),
                            Rc::new(move || wb.measure_xy_repeat(answer)) as Rc<dyn Fn()>,
                        )
                    })
                    .collect(),
            )
        }
        // Time to an event: which value means it happened (Q1194).
        Item::OneRow if m.survival.is_some() => {
            use crate::quick::measure::survival as model;
            let s = m.survival.as_ref().expect("checked above");
            let values = q
                .measure
                .as_ref()
                .and_then(|(_, ui)| {
                    ui.grid.with_untracked(|g| {
                        model::shape(g, s.picked).map(|sh| model::event_values(g, &sh))
                    })
                })
                .unwrap_or_default();
            let w = model::event_words(&s.event_name);
            let now = s.event_value.as_ref().map(|k| k.value.clone());
            pills(
                values
                    .into_iter()
                    .map(|v| {
                        let wb = wb.clone();
                        let pick = v.clone();
                        (
                            format!("{v} = {}", w.happened),
                            now.as_deref() == Some(v.as_str()),
                            Rc::new(move || wb.measure_event_value(pick.clone())) as Rc<dyn Fn()>,
                        )
                    })
                    .collect(),
            )
        }
        // Counts: what each count is (Q1197).
        Item::OneRow if m.counts.is_some() => {
            use sandhill_proto::CountIs;
            let now = m
                .counts
                .as_ref()
                .and_then(|c| c.each_is.as_ref())
                .map(|k| k.value);
            pills(
                [CountIs::Person, CountIs::Cells]
                    .into_iter()
                    .map(|answer| {
                        let wb = wb.clone();
                        (
                            match answer {
                                CountIs::Person => "A separate person or sample".to_string(),
                                CountIs::Cells => "Cells from a few samples".to_string(),
                            },
                            now == Some(answer),
                            Rc::new(move || wb.measure_each_count(answer)) as Rc<dyn Fn()>,
                        )
                    })
                    .collect(),
            )
        }
        Item::OneRow if m.xy.is_some() => {
            let now = m.one_row_is.as_ref().map(|k| k.value);
            pills(
                [OneRowIs::Sample, OneRowIs::Repeat]
                    .into_iter()
                    .map(|answer| {
                        let wb = wb.clone();
                        (
                            match answer {
                                OneRowIs::Repeat => "The same one again".to_string(),
                                _ => "A separate one each time".to_string(),
                            },
                            now == Some(answer),
                            Rc::new(move || wb.measure_one_row(answer)) as Rc<dyn Fn()>,
                        )
                    })
                    .collect(),
            )
        }
        Item::OneRow if m.two_way.is_some() => {
            use sandhill_proto::RepeatIs;
            let now = crate::quick::measure::two_way::repeat_is(m);
            pills(
                [
                    RepeatIs::Sample,
                    RepeatIs::Experiment,
                    RepeatIs::Subject,
                    RepeatIs::Repeat,
                ]
                .into_iter()
                .map(|answer| {
                    let wb = wb.clone();
                    (
                        answer.label().to_string(),
                        now == Some(answer),
                        Rc::new(move || wb.measure_each_repeat(answer)) as Rc<dyn Fn()>,
                    )
                })
                .collect(),
            )
        }
        // Matched by (Q1213): any column but the time, the event and the
        // groups whose every value holds more than one group, or none.
        Item::Matched => {
            use crate::quick::measure::survival as model;
            let (Some(s), Some((_, ui))) = (m.survival.as_ref(), q.measure.as_ref()) else {
                return view();
            };
            let g = ui.grid.get_untracked();
            let Some(sh) = model::shape(&g, s.picked) else {
                return view();
            };
            let Some(gc) = sh.group else {
                return view();
            };
            let mut choices: Vec<Choice> = (0..=g.cols())
                .filter(|&c| {
                    c != sh.time && Some(c) != sh.event && c != gc && model::matches(&g, c, gc)
                })
                .map(|c| {
                    let wb = wb.clone();
                    (
                        model::heading(&g, c),
                        s.strata_column == Some(c),
                        Rc::new(move || wb.measure_strata(Some(c))) as Rc<dyn Fn()>,
                    )
                })
                .collect();
            let wb2 = wb.clone();
            choices.push((
                "Not matched".to_string(),
                s.strata_column.is_none(),
                Rc::new(move || wb2.measure_strata(None)),
            ));
            pills(choices)
        }
        Item::OneRow => {
            let now = m.one_row_is.as_ref().map(|k| k.value);
            pills(
                [OneRowIs::Sample, OneRowIs::Experiment, OneRowIs::Repeat]
                    .into_iter()
                    .map(|answer| {
                        let wb = wb.clone();
                        (
                            answer.label().to_string(),
                            now == Some(answer),
                            Rc::new(move || wb.measure_one_row(answer)) as Rc<dyn Fn()>,
                        )
                    })
                    .collect(),
            )
        }
        Item::Control if !crate::quick::measure::spec::has_control(m, &m.groups.value) => view()
            .child(line(
                "Choose what is compared in Change…, beside the test.",
                p.muted,
            )),
        Item::Control => {
            let now = crate::quick::measure::spec::control(m, &m.groups.value);
            pills(
                m.groups
                    .value
                    .iter()
                    .map(|g| {
                        let (wb, g2) = (wb.clone(), g.clone());
                        (
                            g.clone(),
                            now.as_deref() == Some(g.as_str()),
                            Rc::new(move || wb.measure_set_control(g2.clone())) as Rc<dyn Fn()>,
                        )
                    })
                    .collect(),
            )
        }
        Item::CompareAs => pills(
            [
                ("Differences, as measured", CompareAs::Differences),
                ("Ratios", CompareAs::Ratios),
            ]
            .into_iter()
            .map(|(label, as_)| {
                let wb = wb.clone();
                (
                    label.to_string(),
                    m.compare_as == as_,
                    Rc::new(move || wb.measure_set_compare_as(as_)) as Rc<dyn Fn()>,
                )
            })
            .collect(),
        ),
        Item::Measured => {
            let Some((_, ui)) = q.measure.as_ref().filter(|(name, _)| *name == table.name) else {
                return view();
            };
            let ui = *ui;
            if ui.values_name.with_untracked(String::is_empty) {
                ui.values_name.set(
                    m.values_name
                        .as_ref()
                        .map(|v| v.value.clone())
                        .unwrap_or_default(),
                );
                ui.unit.set(m.unit.clone().unwrap_or_default());
            }
            let save = wb.clone();
            view()
                .gap(px(look::GAP_4))
                .items_start()
                .child(line(
                    "What was measured, and its unit: they name the axis.",
                    p.muted,
                ))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(look::GAP_4))
                        .child(field(ui.values_name, "What was measured").flex_1())
                        .child(field(ui.unit, "Unit").w(px(GUIDE_NUMBER_FIELD))),
                )
                .child(small_button("Save", Kind::Plain, true, move || {
                    save.measure_set_values(ui.values_name.get_untracked(), ui.unit.get_untracked())
                }))
        }
        _ => view(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn the_comparison_asks_which_group_is_more_open_in_atac_seq() {
        let kind = |kind: &str| -> GuidedAnalysis {
            serde_json::from_value(serde_json::json!({
                "version": 1, "kind": kind, "language": "r", "name": "Study",
                "inputs": [], "steps": []
            }))
            .unwrap()
        };
        let column = |name: &str| -> QuickColumn {
            serde_json::from_value(serde_json::json!({
                "name": name, "kind": "text", "missing": 0, "distinct": 1
            }))
            .unwrap()
        };
        // Find changed regions' results: the regions first, then their
        // nearest genes, which Sandhill reads as the table's genes.
        let regions = [
            column("region_id"),
            column("nearest_gene_id"),
            column("place"),
        ];
        let other_regions = [column("region_id"), column("log2FoldChange")];
        let genes = [column("gene_id")];
        assert_eq!(
            comparison_words(Some(&kind("bulk-atacseq")), &genes),
            (
                "Which group is a positive fold change more open in?",
                "More open in"
            )
        );
        assert_eq!(
            comparison_words(None, &regions).1,
            "More open in",
            "Sandhill's region table explored on its own"
        );
        for other in [Some(kind("bulk-rnaseq")), None] {
            assert_eq!(comparison_words(other.as_ref(), &genes).1, "Higher in");
        }
        assert_eq!(
            comparison_words(None, &other_regions).1,
            "Higher in",
            "a table with region_id but no place isn't Sandhill's ATAC-seq regions"
        );
    }

    /// What a person can type in a number field: numbers in many forms,
    /// and the words Rust reads as numbers that JSON can't hold.
    fn typed() -> impl Strategy<Value = String> {
        prop_oneof![
            prop::sample::select(vec![
                "inf",
                "-inf",
                "+inf",
                "Inf",
                "infinity",
                "-Infinity",
                "NaN",
                "nan",
                "1e999",
                "-1e400",
                "0.05",
                "1",
                "0",
                "-0",
                " 2.5 ",
                "1,234.5",
                "TP53",
                "",
            ])
            .prop_map(str::to_string),
            any::<f64>().prop_map(|v| v.to_string()),
            (-1e6..1e6f64).prop_map(|v| format!("{v:.3}")),
        ]
    }

    proptest! {
        /// Every decimal a typed field takes is a real number
        /// (`docs/design/property-tests-plan.md`, section 3.1): JSON writes
        /// infinity and NaN as null, which the daemon can't read, so a
        /// request carrying one would fail whole.
        #[test]
        fn typed_cutoffs_are_real_numbers_in_range(
            padj in typed(),
            lfc in typed(),
            omnibus in any::<bool>(),
        ) {
            let now = QuickCutoffs { padj: 0.05, lfc: 1.0 };
            let cut = typed_cutoffs(&padj, &lfc, now, omnibus);
            prop_assert!(cut.padj.is_finite() && cut.padj > 0.0 && cut.padj <= 1.0);
            prop_assert!(cut.lfc.is_finite() && cut.lfc >= 0.0);
            if let Ok(v) = padj.trim().parse::<f64>()
                && v.is_finite() && v > 0.0 && v <= 1.0
            {
                prop_assert_eq!(cut.padj, v);
            }
            if omnibus {
                prop_assert_eq!(cut.lfc, now.lfc);
            }
        }
    }

    #[test]
    fn a_typed_infinity_keeps_the_cutoffs_as_they_were() {
        let now = QuickCutoffs {
            padj: 0.05,
            lfc: 1.0,
        };
        // The input proptest shrank to.
        assert_eq!(typed_cutoffs("inf", "+inf", now, false), now);
        assert_eq!(typed_cutoffs("1e999", "inf", now, false), now);
        assert_eq!(typed_cutoffs("NaN", "infinity", now, false), now);
        assert_eq!(
            typed_cutoffs("0.01", "2", now, false),
            QuickCutoffs {
                padj: 0.01,
                lfc: 2.0
            }
        );
    }
}
