//! Experiment design's page, footer and rail line, as drawn in
//! `docs/design/ui/experiment-design/experiment-design-page.html`
//! sections 2 to 5, 7 and 8: Bulk RNA-seq's questions or Bulk ATAC-seq's,
//! and a plan's Your reads before the reads.

use nsh_core::prelude::*;
use sandhill_proto::{
    DesignAdvice, DesignAmount, DesignAnswers, DesignCells, DesignCollected, DesignFind,
    DesignKept, DesignOrganism, DesignQuality, DesignRna, DesignSamples, DesignSource,
    DesignSuggestion, DesignTubes, DesignVariation, GuidedStatus, GuidedStep, WorkItOutChoice,
    design_sample_names, design_work_it_out_line,
};

use super::super::reads::view::{footer_bar, tick};
use super::super::view::{Shown, bold, column, prose, row, t};
use super::{DesignGuide, EXPLANATION, EXPLANATION_ATAC, sheet_file, skipped_page};
use crate::icons::icon;
use crate::look;
use crate::quick::guided::copying::{copied, copies, typed};
use crate::quick::view::{FACT_LABEL, field, gp, heading, line, pill, red_button, small_button};
use crate::welcome::widgets::{self, Kind};
use crate::workbench::Workbench;

/// Work It Out's labels: "The samples are" on one line.
const WORK_LABEL: f32 = 120.0;
/// The groups table's columns.
const GROUP_NAME: f32 = 140.0;
const GROUP_COUNT: f32 = 96.0;

/// The rail's line: the suggestion's short form once the sheet is made.
pub fn rail(step: &GuidedStep) -> Option<String> {
    (step.status == GuidedStatus::Done)
        .then(|| step.facts["rail"].as_str().map(str::to_owned))
        .flatten()
        .filter(|s| !s.is_empty())
}

pub(super) fn title(name: &str) -> Text {
    text(name.to_string())
        .text_size(move || px(look::title()))
        .line_height(look::title_line())
        .font_weight(FontWeight::SEMIBOLD)
}

/// A question's row: its label, then its pills (and a line beside them).
pub(super) fn question(label: &str, pills: View) -> View {
    question_w(label, FACT_LABEL, pills)
}

fn question_w(label: &str, width: f32, pills: View) -> View {
    view()
        .flex_row()
        .items_start()
        .gap(px(look::GAP_8))
        .min_w(px(0.0))
        .child(
            t(label.to_string())
                .w(px(width))
                .flex_shrink_0()
                .pt(px(look::GAP_4)),
        )
        .child(pills.flex_1().min_w(px(0.0)))
}

pub(super) fn pills() -> View {
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(look::GAP_2))
}

/// One pill per choice, picked when it is the answer.
pub(super) fn choices<T: Copy + PartialEq + serde::Serialize + 'static>(
    wb: &Workbench,
    id: &str,
    all: &[T],
    picked: Option<T>,
    label: fn(T) -> &'static str,
    set: fn(&mut DesignAnswers, T),
) -> View {
    let mut row = pills();
    for &choice in all {
        let wb = wb.clone();
        let name = serde_json::to_value(choice)
            .ok()
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_default();
        row = row.child(
            pill(label(choice), picked == Some(choice), move || {
                wb.design_change(|a| set(a, choice))
            })
            .test_id(&format!("design-{id}-{name}")),
        );
    }
    row
}

/// The open step: the skipped line and Fill In, or the questions with the
/// suggestions below.
pub fn body(s: &Shown, step: &GuidedStep) -> View {
    let p = gp();
    s.wb.design_sync(&s.analysis);
    let d = s.wb.guide.design.get();
    let mut body = column()
        .gap(px(look::GAP_8))
        .test_id("design-page")
        .child(title("Experiment design"));
    // Why it was skipped, said once: the step list says "Skipped" and the
    // footer has Fill In (Juanjose, 2026-12-14, Q1335).
    let Some(answers) = d.answers.clone() else {
        return body.child(prose(skipped_page(&s.analysis)));
    };
    if answers.bench() {
        return super::bench::body(s, step, &d, &answers);
    }
    if answers.chip_cut() {
        return super::chip::body(s, step, &d, &answers);
    }
    let atac = answers.atac();
    body = body.child(prose(if atac { EXPLANATION_ATAC } else { EXPLANATION }));
    if let Some(error) = &d.error {
        body = body.child(line(error.clone(), p.err).max_w(|| px(look::reading_measure())));
    }
    let samples = if atac {
        atac_samples_section(s, &d, &answers)
    } else {
        samples_section(s, &d, &answers)
    };
    body.child(samples)
        .child(find_section(&s.wb, &answers))
        .child(groups_section(s, &d, &answers))
        .child(suggestions(s, &d, &answers))
}

/// Bulk ATAC-seq's samples: cells or tissue, fresh or frozen (native
/// chromatin only: no FFPE), how many cells or nuclei, and the organism.
fn atac_samples_section(s: &Shown, d: &DesignGuide, a: &DesignAnswers) -> View {
    let wb = &s.wb;
    let p = gp();
    let mut section = column()
        .gap(px(look::GAP_6))
        .child(heading("Your samples"))
        .child(question(
            "Samples",
            choices(
                wb,
                "samples",
                &[DesignSamples::Cells, DesignSamples::Tissue],
                a.samples,
                DesignSamples::label,
                |a, v| a.samples = Some(v),
            ),
        ));
    if a.samples.is_some() {
        let mut kept = choices(
            wb,
            "kept",
            &[DesignKept::Fresh, DesignKept::Frozen],
            a.kept,
            DesignKept::label,
            |a, v| a.kept = Some(v),
        );
        if a.samples == Some(DesignSamples::Tissue) {
            kept = kept.child(
                line(
                    "No FFPE: ATAC-seq reads native, unfixed chromatin.",
                    p.muted,
                )
                .pl(px(look::GAP_6))
                .test_id("design-no-ffpe"),
            );
        }
        section = section.child(question("Kept as", kept));
    }
    if a.samples == Some(DesignSamples::Tissue) {
        let rich = a.mito_rich;
        let wb2 = wb.clone();
        section = section.child(question(
            "",
            pills()
                .gap(px(look::GAP_6))
                .child(
                    tick(Some(rich), true, "Rich in mitochondria", move |on| {
                        wb2.design_change(|a| a.mito_rich = on)
                    })
                    .test_id("design-mito"),
                )
                .child(t("Rich in mitochondria: heart, muscle")),
        ));
    }
    section
        .child(question(
            "Cells per sample",
            choices(
                wb,
                "cells",
                &DesignCells::ALL,
                a.cells,
                DesignCells::label,
                |a, v| a.cells = Some(v),
            ),
        ))
        .child(question(
            "Organism",
            organism_question(wb, d, a, "It also picks the reference later."),
        ))
}

/// Organism: Human, Mouse and Other… as in Your reads, with `said` below.
pub(super) fn organism_question(
    wb: &Workbench,
    d: &DesignGuide,
    a: &DesignAnswers,
    said: &str,
) -> View {
    let p = gp();
    let other = d.other_organism
        || a.organism
            .is_some_and(|o| !matches!(o, DesignOrganism::Human | DesignOrganism::Mouse));
    let mut organism = choices(
        wb,
        "organism",
        &[DesignOrganism::Human, DesignOrganism::Mouse],
        a.organism,
        DesignOrganism::label,
        |a, v| a.organism = Some(v),
    );
    {
        let wb = wb.clone();
        organism = organism.child(
            pill("Other…", other, move || {
                wb.guide
                    .design
                    .update(|d| d.other_organism = !d.other_organism)
            })
            .test_id("design-organism-other"),
        );
    }
    view()
        .gap(px(look::GAP_4))
        .child(organism)
        .children(other.then(|| {
            choices(
                wb,
                "organism",
                &[
                    DesignOrganism::Zebrafish,
                    DesignOrganism::Rat,
                    DesignOrganism::Own,
                ],
                a.organism,
                DesignOrganism::label,
                |a, v| a.organism = Some(v),
            )
        }))
        .children((!said.is_empty()).then(|| line(said.to_string(), p.muted)))
}

fn samples_section(s: &Shown, d: &DesignGuide, a: &DesignAnswers) -> View {
    let wb = &s.wb;
    let mut section = column()
        .gap(px(look::GAP_6))
        .child(heading("Your samples"))
        .child(question(
            "Samples",
            choices(
                wb,
                "samples",
                &DesignSamples::ALL,
                a.samples,
                DesignSamples::label,
                |a, v| a.samples = Some(v),
            ),
        ));
    match a.samples {
        Some(DesignSamples::Tissue) => {
            section = section.child(question(
                "Kept as",
                choices(
                    wb,
                    "kept",
                    &DesignKept::ALL,
                    a.kept,
                    DesignKept::label,
                    |a, v| a.kept = Some(v),
                ),
            ));
            let rich = a.rich_in_blood;
            let wb2 = wb.clone();
            section = section.child(question(
                "",
                pills()
                    .gap(px(look::GAP_6))
                    .child(
                        tick(Some(rich), true, "Rich in blood", move |on| {
                            wb2.design_change(|a| a.rich_in_blood = on)
                        })
                        .test_id("design-rich"),
                    )
                    .child(t("Rich in blood: spleen, bone marrow, placenta")),
            ));
        }
        Some(DesignSamples::Cells) => {
            section = section.child(question(
                "Kept as",
                choices(
                    wb,
                    "kept",
                    &[DesignKept::Fresh, DesignKept::Frozen],
                    a.kept,
                    DesignKept::label,
                    |a, v| a.kept = Some(v),
                ),
            ));
        }
        Some(DesignSamples::WholeBlood) => {
            section = section.child(question(
                "Collected in",
                choices(
                    wb,
                    "tubes",
                    &DesignTubes::ALL,
                    a.collected_in,
                    DesignTubes::label,
                    |a, v| a.collected_in = Some(v),
                ),
            ));
        }
        None => {}
    }
    // Organism: Human, Mouse and Other… as in Your reads.
    let organism = organism_question(
        wb,
        d,
        a,
        "It also picks the reference later: GENCODE 50 for human, M39 for mouse.",
    );
    section = section
        .child(question("Organism", organism))
        .child(question(
            "RNA per sample",
            choices(
                wb,
                "amount",
                &DesignAmount::ALL,
                a.amount,
                DesignAmount::label,
                |a, v| a.amount = Some(v),
            ),
        ));
    let dv200 = a.asks_dv200();
    section.child(question(
        if dv200 { "DV200" } else { "RNA quality" },
        choices(
            wb,
            "quality",
            if dv200 {
                &DesignQuality::DV200
            } else {
                &DesignQuality::RIN
            },
            // A RIN pill doesn't answer FFPE's question, nor DV200 RIN's.
            a.quality
                .filter(|q| *q == DesignQuality::NotMeasured || q.is_dv200() == dv200),
            DesignQuality::label,
            |a, v| a.quality = Some(v),
        ),
    ))
}

fn find_section(wb: &Workbench, a: &DesignAnswers) -> View {
    if a.atac() {
        return column()
            .gap(px(look::GAP_6))
            .child(heading("What you want to find"))
            .child(question(
                "To find",
                choices(
                    wb,
                    "find",
                    &DesignFind::ATAC,
                    a.find,
                    DesignFind::label,
                    |a, v| a.find = Some(v),
                ),
            ));
    }
    column()
        .gap(px(look::GAP_6))
        .child(heading("What you want to find"))
        .child(question(
            "To find",
            choices(
                wb,
                "find",
                &DesignFind::ALL,
                a.find,
                DesignFind::label,
                |a, v| a.find = Some(v),
            ),
        ))
        .child(question(
            "RNA",
            choices(
                wb,
                "rna",
                &DesignRna::ALL,
                a.rna,
                DesignRna::label,
                |a, v| a.rna = Some(v),
            ),
        ))
}

/// The groups' table, with + Group: the bench asks only this.
pub(super) fn groups_table(s: &Shown, d: &DesignGuide, a: &DesignAnswers) -> View {
    let p = gp();
    let wb = &s.wb;
    let names = design_sample_names(&a.groups, a.paired);
    let cell = |w: f32| view().w(px(w)).flex_shrink_0().min_w(px(0.0));
    let count_heading = if a.atac() { "Replicates" } else { "Samples" };
    let small = look::columns::words();
    // A group's name whole, its field with room for as many letters at
    // every size; the count with its two buttons.
    let name_w = (small.widest(a.groups.iter().map(|g| &g.name)).ceil() + look::GAP_6)
        .max(look::columns::letters(GROUP_NAME));
    let counts = small.widest(a.groups.iter().map(|g| g.samples.to_string()));
    let count_w = (counts.ceil()
        + widgets::row_button_width("−")
        + widgets::row_button_width("+")
        + 2.0 * look::GAP_4)
        .max(small.width(count_heading).ceil())
        .max(GROUP_COUNT);
    let mut table = view().gap(px(look::GAP_2)).child(
        view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_8))
            .child(cell(name_w).child(line("Group", p.muted)))
            .child(cell(count_w).child(line(count_heading, p.muted)))
            .child(line("Names for the tubes", p.muted)),
    );
    let many = a.groups.len() > 1;
    for (ix, (group, tubes)) in a.groups.iter().zip(&names).enumerate() {
        let tubes = match tubes.as_slice() {
            [] => String::new(),
            [one] => one.clone(),
            [first, .., last] => format!("{first} to {last}"),
        };
        if d.removing == Some(ix) {
            let (cancel, remove) = (wb.clone(), wb.clone());
            look::on_escape({
                let wb = wb.clone();
                move || wb.guide.design.update(|d| d.removing = None)
            });
            table = table.child(
                row()
                    .bg(p.ink(look::ROW_HOVER))
                    .rounded(px(look::CONTROL_RADIUS))
                    .px(px(look::GAP_6))
                    .min_h(move || px(look::row()))
                    .child(t(format!(
                        "Remove {}? Its {} the plan.",
                        a.group_names()[ix],
                        match group.samples {
                            1 => "1 sample leaves".to_string(),
                            n => format!("{n} samples leave"),
                        }
                    )))
                    .child(
                        small_button("Cancel", Kind::Plain, true, move || {
                            cancel.guide.design.update(|d| d.removing = None)
                        })
                        .test_id(&format!("design-remove-cancel-{}", ix + 1)),
                    )
                    .child(
                        red_button("Remove", true, move || remove.design_remove_group(ix))
                            .test_id(&format!("design-remove-{}", ix + 1)),
                    ),
            );
            continue;
        }
        let name: View = if d.renaming == Some(ix) {
            let (done, cancel) = (wb.clone(), wb.clone());
            view()
                .child(widgets::on_escape(
                    field(wb.guide.design_text, "")
                        .w(px(name_w - look::GAP_6))
                        .label(format!("New name for {}", group.name))
                        .test_id("design-rename-field")
                        .on_submit(move |_: &str| done.design_rename_done()),
                    move || cancel.guide.design.update(|d| d.renaming = None),
                ))
                .child(typed(wb.guide.design_text))
        } else {
            let wb = wb.clone();
            view()
                .on_press(move || wb.design_rename(ix))
                .tooltip(look::tip("Rename"))
                .test_id(&format!("design-group-name-{}", ix + 1))
                .child(t(group.name.clone()).number_of_lines(1))
        };
        let (fewer, more) = (wb.clone(), wb.clone());
        let count = view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_4))
            .child(
                small_button("−", Kind::Plain, group.samples > 1, move || {
                    fewer.design_group_samples(ix, -1)
                })
                .label(format!("One sample fewer in {}", group.name))
                .test_id(&format!("design-fewer-{}", ix + 1)),
            )
            .child(
                t(group.samples.to_string())
                    .select_none()
                    .test_id(&format!("design-count-{}", ix + 1)),
            )
            .child(
                small_button("+", Kind::Plain, true, move || {
                    more.design_group_samples(ix, 1)
                })
                .label(format!("One sample more in {}", group.name))
                .test_id(&format!("design-more-{}", ix + 1)),
            )
            .select_none();
        let mut r = view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_8))
            .min_h(move || px(look::row()))
            .child(cell(name_w).child(name))
            .child(
                cell(count_w)
                    .child(count)
                    .child(copied(group.samples.to_string())),
            )
            .child(line(tubes, p.muted).flex_1().min_w(px(0.0)));
        if many {
            let wb = wb.clone();
            r = r.child(
                widgets::icon_button("xmark", false)
                    .label(format!("Remove {}", group.name))
                    .test_id(&format!("design-remove-ask-{}", ix + 1))
                    .on_press(move || {
                        wb.guide.design.update(|d| {
                            d.removing = Some(ix);
                            d.renaming = None;
                        })
                    }),
            );
        }
        table = table.child(r);
    }
    // ChIP-seq, CUT&RUN and CUT&Tag: the controls after the groups.
    if a.chip_cut() {
        table = table.children(super::chip::controls_row(a, name_w, count_w));
    }
    let add = {
        let wb = wb.clone();
        small_button("+ Group", Kind::Plain, a.groups.len() < 12, move || {
            wb.design_add_group()
        })
        .test_id("design-add-group")
    };
    view()
        .gap(px(look::GAP_2))
        .test_id("design-groups")
        .child(copies(table))
        .child(row().child(add))
}

fn groups_section(s: &Shown, d: &DesignGuide, a: &DesignAnswers) -> View {
    let p = gp();
    let wb = &s.wb;
    let table = groups_table(s, d, a);
    let paired = {
        let wb = wb.clone();
        pills()
            .gap(px(look::GAP_6))
            .child(
                tick(Some(a.paired), true, "Paired", move |on| {
                    wb.design_change(|a| a.paired = on)
                })
                .test_id("design-paired"),
            )
            .child(t("Paired: the same person or animal in each group"))
    };
    let collected = choices(
        wb,
        "collected",
        &DesignCollected::ALL,
        a.collected,
        DesignCollected::label,
        |a, v| a.collected = Some(v),
    );
    let in_batches = a.collected == Some(DesignCollected::InBatches);
    let collected = if in_batches {
        collected.child(batches(wb, a))
    } else {
        collected.child(line("Days, litters or plates.", p.muted).pl(px(look::GAP_6)))
    };
    // ATAC-seq has no pairs: each sample is one replicate of its group.
    let mut section = column()
        .gap(px(look::GAP_6))
        .child(heading(if a.atac() {
            "Groups, replicates and batches"
        } else {
            "Groups and batches"
        }))
        .child(question("Groups", table))
        .children((!a.atac()).then(|| question("", paired)))
        .child(question("Collected", collected));
    if in_batches {
        let spread = super::batches_line(a).unwrap_or_else(|| {
            "Days, litters or plates. Set how many, and Sandhill fills in each sample’s batch in the sheet.".into()
        });
        section = section.child(question(
            "",
            view()
                .test_id("design-batches-line")
                .child(line(spread, p.muted).max_w(|| px(look::reading_measure()))),
        ));
    }
    section
}

/// "Batches: − 2 +" beside In batches (question 860); not set at first.
pub(super) fn batches(wb: &Workbench, a: &DesignAnswers) -> View {
    let p = gp();
    let (fewer, more) = (wb.clone(), wb.clone());
    let count = a.batch_count();
    view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_4))
        .pl(px(look::GAP_8))
        .test_id("design-batches")
        .child(t("Batches"))
        .child(
            small_button("−", Kind::Plain, count.is_some(), move || {
                fewer.design_batches_by(-1)
            })
            .label("One batch fewer")
            .test_id("design-batches-fewer"),
        )
        .child(view().test_id("design-batches-count").child(match count {
            Some(n) => t(n.to_string()),
            None => line("–", p.muted),
        }))
        .child(
            small_button(
                "+",
                Kind::Plain,
                super::next_batches(a, 1) != count,
                move || more.design_batches_by(1),
            )
            .label("One batch more")
            .test_id("design-batches-more"),
        )
}

/// A source: its short name, which opens it in the browser.
fn source_link(wb: &Workbench, source: &DesignSource) -> View {
    let p = gp();
    let url = source.url.clone();
    let wb = wb.clone();
    view()
        .cursor_pointer()
        .role(AccessibilityRole::Link)
        .label(format!("{}: open in the browser", source.short))
        .tooltip(look::tip(&source.url))
        .test_id(&format!("design-source-{}", source.id))
        .on_press(move || {
            let url = url.clone();
            wb.task(async move {
                let _ = open_url(&url).await;
            });
        })
        .child(look::link(line(source.short.clone(), p.text)))
}

fn rule_of_thumb() -> View {
    let p = gp();
    view()
        .px(px(look::GAP_4))
        .rounded(px(look::CONTROL_RADIUS))
        .border(px(look::HAIRLINE))
        .border_color(p.line)
        .tooltip(look::tip(
            "Sandhill’s reading of the sources, not a number a source states.",
        ))
        .child(line("rule of thumb", p.muted))
}

fn sources_line(wb: &Workbench, s: &DesignSuggestion) -> View {
    let p = gp();
    let mut r = view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(look::GAP_4));
    for (ix, source) in s.sources.iter().enumerate() {
        if ix > 0 {
            r = r.child(line("·", p.faint));
        }
        r = r.child(source_link(wb, source));
    }
    if s.rule_of_thumb {
        r = r.child(rule_of_thumb());
    }
    r
}

/// One suggestion: the setting, then the suggestion, why and the sources.
pub(super) fn suggestion_row(s: &Shown, item: &DesignSuggestion, extra: Option<View>) -> View {
    let p = gp();
    let mut right = view()
        .gap(px(look::GAP_2))
        .flex_1()
        .min_w(px(0.0))
        .max_w(|| px(look::reading_measure()))
        .child(bold(item.suggest.clone()));
    if !item.why.is_empty() {
        right = right.child(line(item.why.clone(), p.muted));
    }
    if !item.sources.is_empty() || item.rule_of_thumb {
        right = right.child(sources_line(&s.wb, item));
    }
    right = right.children(extra);
    view()
        .flex_row()
        .items_start()
        .gap(px(look::GAP_8))
        .py(px(look::GAP_4))
        .border_t(px(look::HAIRLINE))
        .border_t_color(p.line)
        .test_id(&format!("design-suggest-{}", item.setting))
        .child(t(item.label.clone()).w(px(FACT_LABEL)).flex_shrink_0())
        .child(right)
}

pub(super) fn suggestions(s: &Shown, d: &DesignGuide, a: &DesignAnswers) -> View {
    let p = gp();
    let mut section = column()
        .gap(px(look::GAP_6))
        .test_id("design-suggestions")
        .child(heading("What Sandhill suggests"));
    let Some(advice) = d.advice.as_ref().filter(|advice| advice.complete) else {
        return section.child(line(
            "Answer every question above and the suggestions appear here, each with its reason and source.",
            p.muted,
        ));
    };
    // ChIP's notes are beside the checks, as drawn.
    for note in advice
        .suggestions
        .iter()
        .filter(|s| s.group == "note" && !a.chip_cut())
    {
        section = section.child(
            view()
                .flex_row()
                .items_start()
                .gap(px(look::GAP_6))
                .child(icon("info.circle", look::icon_small, p.warn))
                .child(line(note.suggest.clone(), p.text).max_w(|| px(look::reading_measure())))
                .test_id(&format!("design-note-{}", note.rule)),
        );
    }
    section = section.child(
        bold(advice.summary.clone())
            .max_w(|| px(look::reading_measure()))
            .test_id("design-summary"),
    );
    // What was suggested stays as it was shown; a newer rule shows beside
    // it, never replacing it silently (section 5).
    let stored = super::design(&s.analysis)
        .filter(|design| design.rules_version != 0 && design.rules_version < advice.rules_version);
    let shown = |item: &DesignSuggestion| -> (DesignSuggestion, Option<View>) {
        let older = stored.and_then(|design| {
            design
                .suggestions
                .iter()
                .find(|old| old.setting == item.setting && old.suggest != item.suggest)
        });
        match older {
            Some(old) => (
                old.clone(),
                Some(
                    view().child(
                        line(format!("Sandhill now suggests: {}", item.suggest), p.text)
                            .test_id(&format!("design-now-{}", item.setting)),
                    ),
                ),
            ),
            None => (item.clone(), None),
        }
    };
    for item in advice.suggestions.iter().filter(|s| s.group == "suggest") {
        let (item, now) = shown(item);
        // Work It Out under Samples, or ATAC-seq's Replicates.
        let extra = if item.setting == "samples" || (a.atac() && item.setting == "replicates") {
            Some(
                view()
                    .gap(px(look::GAP_4))
                    .children(now)
                    .children(more_than_planned(d, a, advice))
                    .child(work_it_out(s, d, a, advice)),
            )
        } else {
            now
        };
        section = section.child(suggestion_row(s, &item, extra));
    }
    let prepare: Vec<&DesignSuggestion> = advice
        .suggestions
        .iter()
        .filter(|s| s.group == "prepare")
        .collect();
    if !prepare.is_empty() {
        section = section.child(heading("Before sequencing"));
        for item in prepare {
            let (item, now) = shown(item);
            section = section.child(suggestion_row(s, &item, now));
        }
    }
    section = section.child(
        line(
            format!(
                "Sandhill’s suggestions, from sources checked on {}. {}",
                long_date(&advice.rules_checked),
                if a.bench() {
                    "Your lab’s own way comes first."
                } else {
                    "Your facility’s own advice comes first."
                }
            ),
            p.muted,
        )
        .pt(px(look::GAP_6)),
    );
    if let Some(sheet) = &d.made
        && let Some(note) = &sheet.note
    {
        section = section.child(line(note.clone(), p.warn).max_w(|| px(look::reading_measure())));
    }
    section
}

/// "2026-12-06" → "6 December 2026".
fn long_date(date: &str) -> String {
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let mut parts = date.splitn(3, '-');
    match (
        parts.next().and_then(|y| y.parse::<u32>().ok()),
        parts.next().and_then(|m| m.parse::<usize>().ok()),
        parts.next().and_then(|d| d.parse::<u32>().ok()),
    ) {
        (Some(year), Some(month @ 1..=12), Some(day)) => {
            format!("{day} {} {year}", MONTHS[month - 1])
        }
        _ => date.to_owned(),
    }
}

fn fold_label(fold: f64) -> String {
    if fold.fract() == 0.0 {
        format!("{fold:.0}-fold")
    } else {
        format!("{fold}-fold")
    }
}

/// Work It Out's choice: the one saved, else 2-fold in people, as its
/// panel opens.
fn work_it_out_choice(a: &DesignAnswers) -> WorkItOutChoice {
    a.work_it_out.unwrap_or(WorkItOutChoice {
        fold: 2.0,
        variation: DesignVariation::People,
    })
}

/// One plain line when Work It Out, used, gives more samples per group
/// than the plan has (question 860).
fn more_than_planned(d: &DesignGuide, a: &DesignAnswers, advice: &DesignAdvice) -> Option<View> {
    if !d.work_it_out && a.work_it_out.is_none() {
        return None;
    }
    let choice = work_it_out_choice(a);
    let n = advice
        .work_it_out
        .iter()
        .find(|row| (row.fold - choice.fold).abs() < 1e-9)?
        .samples(choice.variation);
    let said = design_work_it_out_line(a, n, choice.fold)?;
    Some(
        view()
            .test_id("design-work-it-out-more")
            .child(line(said, gp().text).max_w(|| px(look::reading_measure()))),
    )
}

/// Work It Out under the Samples suggestion: the change to find and how
/// much the samples vary, the answer in words and the three-line table.
fn work_it_out(s: &Shown, d: &DesignGuide, a: &DesignAnswers, advice: &DesignAdvice) -> View {
    let p = gp();
    let wb = s.wb.clone();
    let toggle = view()
        .role(AccessibilityRole::Button)
        .test_id("design-work-it-out")
        .on_press(move || wb.guide.design.update(|d| d.work_it_out = !d.work_it_out))
        // Words one clicks: a link's look (Q1509 A).
        .child(look::link(line(
            if d.work_it_out {
                "Hide the Working"
            } else {
                "Work It Out…"
            },
            p.text,
        )));
    if !d.work_it_out {
        return view().child(toggle);
    }
    let choice = work_it_out_choice(a);
    let mut folds = pills();
    for row in &advice.work_it_out {
        let wb = s.wb.clone();
        let fold = row.fold;
        folds = folds.child(
            pill(
                &fold_label(fold),
                (choice.fold - fold).abs() < 1e-9,
                move || {
                    wb.design_change(|a| {
                        let variation = a
                            .work_it_out
                            .map_or(DesignVariation::People, |w| w.variation);
                        a.work_it_out = Some(WorkItOutChoice { fold, variation });
                    })
                },
            )
            .test_id(&format!("design-fold-{fold}")),
        );
    }
    let mut kinds = pills();
    for variation in DesignVariation::ALL {
        let wb = s.wb.clone();
        kinds = kinds.child(
            pill(
                variation.label(),
                choice.variation == variation,
                move || {
                    wb.design_change(|a| {
                        let fold = a.work_it_out.map_or(2.0, |w| w.fold);
                        a.work_it_out = Some(WorkItOutChoice { fold, variation });
                    })
                },
            )
            .test_id(&format!("design-variation-{variation:?}").to_lowercase()),
        );
    }
    let n = advice
        .work_it_out
        .iter()
        .find(|row| (row.fold - choice.fold).abs() < 1e-9)
        .map_or(0, |row| row.samples(choice.variation));
    let mut table = view().gap(px(look::GAP_2)).child(
        view()
            .flex_row()
            .gap(px(look::GAP_8))
            .child(line("Change", p.muted).w(px(FACT_LABEL)))
            .child(line("Samples per group", p.muted)),
    );
    for row in &advice.work_it_out {
        let picked = (row.fold - choice.fold).abs() < 1e-9;
        let color = if picked { p.text } else { p.muted };
        table = table.child(
            view()
                .flex_row()
                .gap(px(look::GAP_8))
                .child(line(fold_label(row.fold), color).w(px(FACT_LABEL)))
                .child(line(row.samples(choice.variation).to_string(), color)),
        );
    }
    let mut source_row = view().flex_row().items_center().gap(px(look::GAP_4));
    for (ix, source) in advice.work_it_out_sources.iter().enumerate() {
        if ix > 0 {
            source_row = source_row.child(line("·", p.faint));
        }
        source_row = source_row.child(source_link(&s.wb, source));
    }
    let panel = view()
        .gap(px(look::GAP_6))
        .p(px(look::GAP_8))
        .rounded(px(look::CONTROL_RADIUS))
        .border(px(look::HAIRLINE))
        .border_color(p.line)
        .test_id("design-work-it-out-panel")
        .child(bold("Work it out"))
        .child(question_w("Smallest change", WORK_LABEL, folds))
        .child(question_w("The samples are", WORK_LABEL, kinds))
        .child(
            bold(format!(
                "About {n} samples per group finds a {} change in a {} with about 20 reads per sample, 8 times in 10.",
                fold_label(choice.fold),
                if a.atac() { "region" } else { "gene" }
            ))
            .test_id("design-work-it-out-answer"),
        )
        .child(table)
        .child(line(
            if a.atac() {
                "One region at a time, worked out as for genes, with how much samples usually vary, not your own samples, and a strict test (p below 0.01), since thousands of regions are tested. It leaves out batches, and for ATAC-seq regions it is rougher still. A rough guide, not a promise."
            } else {
                "One gene at a time, with how much samples usually vary, not your own samples, and a strict test (p below 0.01), since thousands of genes are tested. It leaves out pairs and batches, and pairs need fewer. A rough guide, not a promise."
            },
            p.muted,
        ).max_w(|| px(look::reading_measure())))
        .child(source_row);
    view().gap(px(look::GAP_6)).child(toggle).child(panel)
}

/// The footer: Fill In for the skipped step; Make the Sheet until it is
/// made; then Open the Sheet, Show in Finder and Continue.
pub fn footer(s: &Shown, step: &GuidedStep) -> View {
    let p = gp();
    let d = s.wb.guide.design.get();
    let wb = s.wb.clone();
    let Some(answers) = d.answers.as_ref() else {
        return footer_bar(
            None,
            String::new(),
            vec![
                small_button("Fill In", Kind::Primary, true, move || wb.design_fill_in())
                    .test_id("design-fill-in"),
            ],
        );
    };
    if answers.bench() {
        return super::bench::footer(s, step, &d, answers);
    }
    let complete = answers.complete();
    let chip = answers.chip_cut();
    let made = d.made.clone().filter(|_| step.status == GuidedStatus::Done);
    if d.making {
        return footer_bar(None, "Making the sheet…".into(), Vec::new());
    }
    if let Some(sheet) = made {
        // ChIP-seq's says what comes next, as drawn (`design-sheet`).
        let shown = if chip {
            "The sheet is written. Send it with the samples; Your reads asks for the reads when they come.".to_string()
        } else {
            format!("Sheet made: {}", sheet_file(&sheet))
        };
        let (open, finder, next) = (wb.clone(), wb.clone(), wb.clone());
        let mut buttons = vec![
            small_button("Open the Sheet", Kind::Plain, true, move || {
                open.design_open_sheet()
            })
            .test_id("design-open-sheet"),
        ];
        if s.wb.host == sandhill_link::LOCAL {
            buttons.push(
                small_button("Show in Finder", Kind::Plain, true, move || {
                    finder.design_show_in_finder()
                })
                .test_id("design-show-in-finder"),
            );
        }
        buttons.push(
            small_button("Continue", Kind::Primary, !d.saving, move || {
                next.guided_open_next(sandhill_proto::GuidedStepId::Design)
            })
            .test_id("guided-continue"),
        );
        let mark = if sheet.pdf.is_some() || sheet.note.is_none() {
            ("step.done", p.ok)
        } else {
            ("warning", p.warn)
        };
        return footer_bar(Some(mark), shown, buttons);
    }
    let again = d.made.is_some();
    let message = if !complete {
        "Answer every question to make the sheet for your sequencing facility."
    } else if !answers.sheet_ready() {
        // Not decided yet (Q1249): the sheet waits for a method.
        "Choose a method to make the sheet."
    } else if again {
        "The answers changed since the sheet was made: make it again."
    } else {
        "Make the sheet to send to your sequencing facility."
    };
    let ready = answers.sheet_ready() && !d.saving;
    footer_bar(
        None,
        message.into(),
        vec![
            small_button(
                if again {
                    "Make the Sheet Again"
                } else {
                    "Make the Sheet"
                },
                Kind::Primary,
                ready,
                move || wb.design_make_sheet(),
            )
            .test_id("design-make-sheet"),
        ],
    )
}

/// The skipped step's row: faint, "Skipped: …", and a press opens it
/// (Experiment design, and Pathways with fewer than 10 changed, Q1232).
pub fn skipped_row(
    wb: &Workbench,
    ix: usize,
    id: sandhill_proto::GuidedStepId,
    label: &str,
    summary: &'static str,
    shown: bool,
) -> View {
    let p = gp();
    let faint = p.faint;
    let wb = wb.clone();
    let row = view()
        .flex_row()
        .items_start()
        .gap(px(look::GAP_8))
        .p(px(look::GAP_6))
        .min_h(move || px(look::row()))
        .rounded(px(look::CONTROL_RADIUS))
        .hover(move |st| st.bg(p.ink(look::ROW_HOVER)))
        .test_id(&format!("guided-step-{}", ix + 1))
        .role(AccessibilityRole::Button)
        .label(label.to_string())
        .on_press(move || wb.guided_open(id))
        .child(
            view().w(move || px(look::icon())).items_center().child(
                view()
                    .size(move || px(look::icon_small()))
                    .rounded_full()
                    .border_1()
                    .border_color(faint),
            ),
        )
        .child(
            view()
                .flex_col()
                .flex_1()
                .min_w(px(0.0))
                .child(line(format!("{} {label}", ix + 1), p.muted).number_of_lines(1))
                .child(line(summary, faint).number_of_lines(2)),
        );
    if shown { look::selected(row) } else { row }
}

/// A later step of a small RNA plan: its number and name, faint.
pub fn faint_row(ix: usize, label: &str) -> View {
    let p = gp();
    let faint = p.faint;
    view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_8))
        .p(px(look::GAP_6))
        .min_h(move || px(look::row()))
        .test_id(&format!("guided-step-{}", ix + 1))
        .tooltip(look::tip(super::SMALL_RNA_LATER))
        .child(
            view().w(move || px(look::icon())).items_center().child(
                view()
                    .size(move || px(look::icon_small()))
                    .rounded_full()
                    .border_1()
                    .border_color(faint),
            ),
        )
        .child(line(format!("{} {label}", ix + 1), p.muted).number_of_lines(1))
}

// ---- A plan's Your reads -----------------------------------------------------

/// "Count on:" (ATAC-seq's "Find the peaks on:"): the devices the reads can
/// be on, the one chosen in front, built as Start an Analysis's row.
fn reads_device_row(s: &Shown, d: &DesignGuide, atac: bool) -> View {
    let p = gp();
    let label = if atac {
        "Find the peaks on:"
    } else {
        "Count on:"
    };
    let hosts = super::reads_hosts(&s.analysis, &s.wb.host);
    let chosen = super::reads_host(d, &s.analysis, &s.wb.host);
    let mut picker = view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(look::GAP_6))
        .test_id("design-reads-host")
        // "Find the peaks on:" is wider than the other labels: it never wraps.
        .child(t(label).min_w(px(FACT_LABEL)).flex_shrink_0());
    if hosts.is_empty() {
        let wb = s.wb.clone();
        return picker
            .child(line("No server is connected.", p.muted))
            .child(
                small_button("Connect to Server…", Kind::Plain, true, move || {
                    wb.reads_use_server()
                })
                .test_id("design-connect-server"),
            );
    }
    if let [only] = hosts.as_slice() {
        return picker.child(t(crate::welcome::host_label(only)));
    }
    for host in hosts {
        let picked = chosen.as_deref() == Some(host.as_str());
        let wb = s.wb.clone();
        let id = format!("design-reads-host-{host}");
        picker = picker.child(
            small_button(
                &crate::welcome::host_label(&host),
                if picked { Kind::Primary } else { Kind::Plain },
                !d.attaching,
                move || wb.design_choose_reads_host(host.clone()),
            )
            .test_id(&id),
        );
    }
    picker
}

/// Your reads in a plan, before the reads: the device, where they are,
/// what was found, and that the plan's samples list and organism are
/// used. Reads on another device continue the analysis there.
pub fn reads_body(s: &Shown) -> View {
    let p = gp();
    let d = s.wb.guide.design.get();
    let design = super::design(&s.analysis);
    let answers = design.and_then(|d| d.answers.as_ref());
    // ATAC-seq, ChIP-seq, CUT&RUN and CUT&Tag: the peaks are found on a
    // server.
    let atac = s.analysis.kind.peaks();
    let chip = s.analysis.kind == sandhill_proto::GuidedKind::ChipCut;
    let mut page = column()
        .test_id("design-reads-page")
        .child(title("Your reads"));
    if super::small_rna_plan(&s.analysis) {
        return page
            .child(prose(
                "Sandhill can’t analyse small RNA yet: the plan and its sheet are kept in design/, and the reads aren’t counted here.",
            ));
    }
    // Continued on another device: where, and Open It.
    if let Some(continued) = design.and_then(|d| d.continued.as_ref()) {
        let wb = s.wb.clone();
        return page
            .child(prose(format!(
                "This analysis continued on {}, where the reads are, with your plan copied into it.",
                crate::welcome::host_label(&continued.host)
            )))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(look::GAP_8))
                    .test_id("design-continued")
                    .child(t("Continued in").w(px(FACT_LABEL)).flex_shrink_0())
                    .child(line(continued.path.clone(), p.text).flex_1().min_w(px(0.0)))
                    .child(
                        small_button("Open It", Kind::Primary, true, move || {
                            wb.design_open_continued()
                        })
                        .test_id("design-open-continued"),
                    ),
            );
    }
    page = page.child(prose(if chip {
        "When the facility’s FASTQ files come, choose the server that holds them and their folder. Sandhill links to them without copying, takes each library’s group, replicate, antibody and control from your plan, and says plainly where the reads differ from it. The reads win: the peaks are found in them as they are."
    } else if atac {
        "When the facility’s FASTQ files come, choose the server that holds them and their folder. Sandhill links to them without copying, takes each sample’s group and replicate from your plan, and says plainly where the reads differ from it. The reads win: the peaks are found in them as they are."
    } else {
        "When the facility’s FASTQ files come, choose where they are and their folder. Sandhill links to them without copying, uses your plan’s samples list as the sample sheet and its organism, and says plainly where the reads differ from the plan. The reads win: they are counted as they are."
    }));
    page = page.child(reads_device_row(s, &d, atac));
    let host = super::reads_host(&d, &s.analysis, &s.wb.host);
    let elsewhere = host.as_deref().is_some_and(|h| h != s.wb.host);
    let wb = s.wb.clone();
    let folder = view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_8))
        .child(t("Reads folder").w(px(FACT_LABEL)).flex_shrink_0())
        .child(
            line(
                d.reads_folder
                    .clone()
                    .unwrap_or_else(|| "None chosen".into()),
                if d.reads_folder.is_some() {
                    p.text
                } else {
                    p.muted
                },
            )
            .flex_1()
            .min_w(px(0.0)),
        )
        .child(
            small_button(
                "Choose the Folder…",
                Kind::Plain,
                !d.attaching && host.is_some(),
                move || wb.design_reads_folder(),
            )
            .test_id("design-reads-choose"),
        );
    page = page.child(folder);
    if d.looking {
        page = page.child(line("Looking for FASTQ files…", p.muted));
    }
    match &d.found {
        Some(Ok(found)) if found.samples.is_empty() => {
            page = page.child(line(
                "No FASTQ files found there. Sandhill looks in the folder and two folders down.",
                p.warn,
            ));
        }
        Some(Ok(found)) => {
            page = page.child(
                bold(super::super::reads::words::summary(
                    &found.samples,
                    &found.folder,
                ))
                .test_id("design-reads-found"),
            );
        }
        Some(Err(err)) => page = page.child(line(err.clone(), p.err)),
        None => {}
    }
    let sheet = match (design.is_some_and(|d| d.sheet.is_some()), atac) {
        (true, true) if chip => {
            "Sample sheet: design/samples.csv, from your plan, fills Your reads’ Group, Replicate, Antibody and Control columns."
        }
        (true, true) => {
            "Groups and replicates: design/samples.csv, from your plan, fill Your reads’ Group and Replicate columns."
        }
        (true, false) => {
            "Sample sheet: design/samples.csv, from your plan: each sample’s group (and person and batch when planned)."
        }
        (false, _) => {
            "Sample sheet: make the sheet in Experiment design and its samples list becomes the sample sheet."
        }
    };
    page = page.child(line(sheet, p.muted).max_w(|| px(look::reading_measure())));
    if let Some(organism) = answers.and_then(|a| a.organism) {
        let said = if organism == DesignOrganism::Own {
            "Organism: your own reference files, from your plan; choose them in Your reads once the reads are in.".to_string()
        } else {
            format!(
                "Organism: {}, from your plan; Your reads can change it.",
                organism.label()
            )
        };
        page = page.child(line(said, p.muted));
    }
    if elsewhere && let Some(host) = &host {
        let there = crate::welcome::host_label(host);
        page = page.child(
            line(
                format!(
                    "The reads are on {there}: Continue on {there}… makes the analysis there, with your plan copied into it, and this plan says where it went."
                ),
                p.muted,
            )
            .max_w(|| px(look::reading_measure())),
        );
        if d.continuing {
            page = page.child(continue_place(s, &d, &there));
        }
    }
    if let Some(err) = &d.reads_error {
        page = page.child(line(err.clone(), p.err).max_w(|| px(look::reading_measure())));
    }
    page
}

/// Continue on…'s Name and place, on the reads' device.
fn continue_place(s: &Shown, d: &DesignGuide, there: &str) -> View {
    let p = gp();
    let wb = s.wb.clone();
    column()
        .gap(px(look::GAP_6))
        .test_id("design-continue-place")
        .child(heading(&format!("Name and place on {there}")))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_8))
                .child(t("Name").w(px(FACT_LABEL)).flex_shrink_0())
                .child(
                    field(s.wb.guide.design_name, "Tumour and normal")
                        .flex_1()
                        .label("The analysis’s name")
                        .test_id("design-continue-name"),
                ),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_8))
                .child(t("Goes in").w(px(FACT_LABEL)).flex_shrink_0())
                .child(
                    line(
                        d.continue_parent
                            .clone()
                            .unwrap_or_else(|| "None chosen".into()),
                        if d.continue_parent.is_some() {
                            p.text
                        } else {
                            p.muted
                        },
                    )
                    .flex_1()
                    .min_w(px(0.0)),
                )
                .child(
                    small_button("Change…", Kind::Plain, !d.attaching, move || {
                        wb.design_continue_parent()
                    })
                    .test_id("design-continue-parent"),
                ),
        )
}

/// Its footer: Use a Count Table Instead… (Bulk RNA-seq on This Mac), and
/// Use These Reads, or Continue on… when the reads are on another device.
pub fn reads_footer(s: &Shown) -> View {
    let p = gp();
    let d = s.wb.guide.design.get();
    if super::small_rna_plan(&s.analysis) {
        return footer_bar(
            None,
            "Small RNA analysis isn’t in Sandhill yet.".into(),
            Vec::new(),
        );
    }
    if super::design(&s.analysis).is_some_and(|d| d.continued.is_some()) {
        return footer_bar(
            Some(("step.done", p.ok)),
            "The analysis continued where the reads are.".into(),
            Vec::new(),
        );
    }
    let atac = s.analysis.kind.peaks();
    let host = super::reads_host(&d, &s.analysis, &s.wb.host);
    let there = host
        .as_deref()
        .filter(|h| *h != s.wb.host)
        .map(crate::welcome::host_label);
    let ready = matches!(&d.found, Some(Ok(found)) if !found.samples.is_empty());
    let (counts, reads, place) = (s.wb.clone(), s.wb.clone(), s.wb.clone());
    let mut buttons = Vec::new();
    if s.wb.host == sandhill_link::LOCAL && !atac {
        buttons.push(
            small_button(
                "Use a Count Table Instead…",
                Kind::Plain,
                !d.attaching,
                move || counts.design_use_counts(),
            )
            .test_id("design-use-counts"),
        );
    }
    match &there {
        Some(there) if d.continuing => buttons.push(
            small_button(
                if d.attaching { "Creating…" } else { "Create" },
                Kind::Primary,
                ready && !d.attaching && d.continue_parent.is_some(),
                move || place.design_continue(),
            )
            .test_id("design-continue-create"),
        ),
        Some(there) => buttons.push(
            small_button(
                &format!("Continue on {there}…"),
                Kind::Primary,
                ready && !d.attaching,
                move || reads.design_use_reads(),
            )
            .test_id("design-continue-on"),
        ),
        None => buttons.push(
            small_button(
                "Use These Reads",
                Kind::Primary,
                ready && !d.attaching && host.is_some(),
                move || reads.design_use_reads(),
            )
            .test_id("design-use-reads"),
        ),
    }
    let (mark, message) = if d.attaching {
        (
            None,
            if there.is_some() {
                "Making the analysis where the reads are…"
            } else {
                "Linking the reads to the plan…"
            }
            .to_string(),
        )
    } else if ready {
        (Some(("step.done", p.ok)), "Ready to use these reads".into())
    } else {
        (
            None,
            "Waiting for the reads from the sequencing facility.".into(),
        )
    };
    footer_bar(mark, message, buttons)
}

/// Read quality's notes from the plan: stranded, and the reads' median.
pub fn quality_notes(s: &Shown, quality: &sandhill_proto::ReadsQuality) -> Option<View> {
    let design = super::design(&s.analysis)?;
    let notes = sandhill_proto::design_quality_notes(design, quality);
    notes_row(notes, "design-quality-notes")
}

fn notes_row(notes: Vec<String>, id: &str) -> Option<View> {
    let p = gp();
    if notes.is_empty() {
        return None;
    }
    let mut lines = view().gap(px(look::GAP_2)).flex_1().min_w(px(0.0));
    for said in notes {
        lines = lines.child(line(said, p.text).max_w(|| px(look::reading_measure())));
    }
    Some(
        view()
            .flex_row()
            .items_start()
            .gap(px(look::GAP_8))
            .test_id(id)
            .child(t("From your plan").w(px(FACT_LABEL)).flex_shrink_0())
            .child(lines),
    )
}

/// "From your plan": how the reads that came differ, on Your reads.
pub fn from_plan(s: &Shown) -> Option<View> {
    let compared = super::design(&s.analysis)?.compared.clone();
    notes_row(compared, "design-from-plan")
}
