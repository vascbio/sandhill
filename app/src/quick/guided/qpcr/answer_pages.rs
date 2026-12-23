//! RT-qPCR's answer: the pages of Reference genes and Compare groups
//! (drawn in `docs/design/ui/western-qpcr/`, `reference-genes` and
//! `fold-change`), made from plain values so they draw without a window.
//! Every number the device or R worked out comes from the record; what is
//! shown is rounded half up, the tables keep every digit (Q1056).

use nsh_core::prelude::*;
use sandhill_proto::{
    GuidedCheck, GuidedOutcome, GuidedStatus, GuidedStepId, ImageComparison, ImageGroupTest,
    QpcrEfficiency, QpcrReferences, QpcrTargetKind, QuickPlot, qpcr_half_up,
};
use serde_json::Value;

use super::answer::stability_skipped;
use super::pages::Page;
use crate::look;
use crate::quick::guided::copying::yes_no;
use crate::quick::guided::images::view::{
    Act, Do, Mark, bar, card, cell, cell_text, dropdown, mark_line, muted, split,
};
use crate::quick::guided::reads::view::{table_box, table_row, tick, title};
use crate::quick::guided::view::{bold, column, look_at_note, prose, row, t};
use crate::quick::guided::{finished, step};
use crate::quick::view::{gp, line, pill, small_button};
use crate::welcome::widgets::Kind;

pub const REFERENCES_EXPLAINED: &str = "A reference gene shows how much RNA each sample gave, so it must not change with the treatment. This step checks that before any target is divided by it.";
pub const GUARDS: &str = "If the treatment changes a reference gene, every target looks changed the other way. One reference gene can’t show that it moved; two or more can, because they would have to move together.";
pub const ONE_GENE: &str = "Sandhill goes on, with a warning carried into Compare groups and the report, and shows that gene’s Cq by group so a shift can at least be seen.";
pub const REFERENCES_LOOK: &str = "in the left figure, a group that sits higher in every panel only had less RNA, which is what reference genes are for. A group that steps up or down in one panel alone means that gene answers to the treatment: untick it.";
/// The same with one reference gene, which has one panel and nothing to be
/// told apart from.
pub const ONE_REFERENCE_LOOK: &str = "in the figure, a group that sits higher had less RNA, or the treatment changes this gene. One gene alone can’t tell which.";
pub const COMPARE_LOOK: &str = "the dots before the p-value: three samples that agree are worth more than a small p. On this scale each step up is a doubling. The reference group’s own dots show how much samples differ before any treatment.";

fn button(label: &str, kind: Kind, on: bool, id: &str, act: Act) -> View {
    small_button(label, kind, on, move || act()).test_id(id)
}

fn and_list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [a, b] => format!("{a} and {b}"),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

fn number_word(n: usize) -> String {
    match n {
        1 => "one".into(),
        2 => "two".into(),
        3 => "three".into(),
        4 => "four".into(),
        _ => n.to_string(),
    }
}

/// A shift in cycles, signed: +0.02, −0.13.
pub fn signed(x: f64) -> String {
    let text = qpcr_half_up(x.abs(), 2);
    if x < 0.0 && text != "0.00" {
        format!("−{text}")
    } else {
        format!("+{text}")
    }
}

/// A fold as the drawing prints it: 32, 4.4, 0.30.
pub fn fold(x: f64) -> String {
    if !x.is_finite() {
        return "–".into();
    }
    if x.abs() >= 9.95 {
        return format!("{}", x.round() as i64);
    }
    // Two significant digits, rounded half up on the shown form.
    let digits = if x.abs() >= 1.0 {
        1
    } else {
        2 - x.abs().log10().floor() as i32 - 1
    };
    qpcr_half_up(x, digits.max(0) as usize)
}

/// A p-value as the drawing prints it: < 0.0001, 0.0009, 0.041.
pub fn p_value(p: f64) -> String {
    if !p.is_finite() {
        return "–".into();
    }
    if p < 0.0001 {
        "< 0.0001".into()
    } else if p < 0.001 {
        qpcr_half_up(p, 4)
    } else {
        let digits = (2 - p.log10().floor() as i32 - 1).max(0) as usize;
        qpcr_half_up(p, digits)
    }
}

fn notes_head(checks: &[GuidedCheck]) -> View {
    let n = checks
        .iter()
        .filter(|c| c.outcome != GuidedOutcome::Pass)
        .count();
    view().child(bold(match n {
        0 => "No warnings".to_string(),
        1 => "1 warning".to_string(),
        n => format!("{n} warnings"),
    }))
}

fn check_lines(mut notes: View, checks: &[GuidedCheck]) -> View {
    for c in checks {
        notes = notes.child(mark_line(
            match c.outcome {
                GuidedOutcome::Warning => Mark::Warn,
                GuidedOutcome::Fail => Mark::No,
                GuidedOutcome::Pass => Mark::Ok,
            },
            c.text.clone(),
            false,
        ));
    }
    notes
}

fn step_of<'a>(page: &Page<'a>, id: GuidedStepId) -> Option<&'a sandhill_proto::GuidedStep> {
    page.analysis.steps.iter().find(|s| s.id == id)
}

// ---- Reference genes ------------------------------------------------------

/// The line under the explanation (drawing `reference-genes`).
pub fn references_sentence(r: &QpcrReferences) -> String {
    let names: Vec<String> = r.genes.iter().map(|g| g.gene.clone()).collect();
    let used = r.genes.iter().filter(|g| g.used).count();
    let largest = r
        .genes
        .iter()
        .flat_map(|g| g.shifts.iter().map(|s| s.1.abs()))
        .fold(0.0, f64::max);
    let moving: Vec<&sandhill_proto::QpcrReferenceGene> =
        r.genes.iter().filter(|g| g.moves).collect();
    match names.len() {
        0 => "No target is a reference gene: mark one in Targets.".into(),
        1 => format!(
            "{} is the only reference gene: nothing can check it against another.",
            names[0]
        ),
        n if moving.is_empty() => {
            let others = if n == 2 {
                "the other".to_string()
            } else {
                format!("the other {}", number_word(n - 1))
            };
            let none = if n == 2 { "neither of" } else { "none of" };
            let all = match (used, n) {
                (u, n) if u == n && n == 2 => "Both are used, as their average.".to_string(),
                (u, n) if u == n => format!("All {} are used, as their average.", number_word(n)),
                (1, _) => "One is used.".to_string(),
                (u, _) => format!("{} are used, as their average.", capital(&number_word(u))),
            };
            format!(
                "Between the groups, {none} {} moves against {others} by more than {} cycles. {all}",
                and_list(&names),
                qpcr_half_up(largest, 2)
            )
        }
        _ => {
            let worst = moving
                .iter()
                .map(|g| {
                    let (group, shift) = g
                        .shifts
                        .iter()
                        .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
                        .cloned()
                        .unwrap_or_default();
                    format!("{} moves by {} cycles with {group}", g.gene, signed(shift))
                })
                .collect::<Vec<_>>();
            format!(
                "{} against the other reference genes: it may answer to the treatment. Untick a gene that does.",
                and_list(&worst)
            )
        }
    }
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

pub fn references_body(page: &Page, d: &Do, figures: Option<View>, drawing: bool) -> View {
    let p = gp();
    let head = column()
        .gap(px(look::GAP_8))
        .child(title("Reference genes"))
        .child(prose(REFERENCES_EXPLAINED));
    let mut results = column().gap(px(look::GAP_8));
    if let Some(error) = &page.g.error {
        results = results.child(line(error.clone(), p.err).max_w(px(760.0)));
    }
    let Some(r) = page.qpcr.references.as_ref() else {
        return split(
            page.wide,
            head,
            results.child(muted("Continue Replicates and blanks first.")),
            column(),
        );
    };
    results = results.child(t(references_sentence(r)).max_w(px(760.0)));
    // One drawn while there were three stays until the figures are drawn
    // again.
    let drawn = step(page.analysis, GuidedStepId::ReferenceGenes).is_some_and(|step| {
        let mut figures = step.figures.iter();
        figures.any(|f| f.plot == Some(QuickPlot::QpcrStability))
    });
    let skipped = stability_skipped(r).filter(|_| !drawn);
    let look = match (&skipped, r.genes.len()) {
        (None, _) => REFERENCES_LOOK.to_string(),
        (_, 1) => ONE_REFERENCE_LOOK.to_string(),
        // The only figure there is.
        _ => REFERENCES_LOOK.replacen("in the left figure", "in the figure", 1),
    };
    match figures {
        Some(figures) => results = results.child(figures),
        None => {
            let running = page.g.sending || drawing;
            let (drawn, draw) = if skipped.is_some() {
                ("The figure is drawn in R.", "Draw the Figure")
            } else {
                ("The figures are drawn in R.", "Draw the Figures")
            };
            results = results.child(row().gap(px(look::GAP_8)).child(muted(drawn)).child(button(
                draw,
                Kind::Plain,
                !running,
                "qpcr-draw-references",
                d.act(|wb| wb.qpcr_draw_references()),
            )));
        }
    }
    results = results.children(skipped.map(muted));
    let reference = r.reference_group.clone().unwrap_or_default();
    let others: Vec<String> = {
        let mut seen: Vec<String> = Vec::new();
        for g in &r.genes {
            for (group, _) in &g.shifts {
                if !seen.contains(group) {
                    seen.push(group.clone());
                }
            }
        }
        seen
    };
    let mut header = table_row(true, false)
        .child(cell(Some(150.0), bold("Reference gene")))
        .child(cell(Some(90.0), bold("Mean Cq").text_right()));
    for group in &others {
        header = header.child(cell(
            Some(140.0),
            bold(format!("Shift with {group}")).text_right(),
        ));
    }
    header = header
        .child(cell(Some(110.0), bold("Stability (M)").text_right()))
        .child(cell(Some(50.0), bold("Use")));
    let mut table = table_box().w_full().max_w(px(1100.0)).child(header);
    for (i, g) in r.genes.iter().enumerate() {
        let mut line_row = table_row(false, i % 2 == 1)
            .test_id(&format!("qpcr-reference-{i}"))
            .child(cell(Some(150.0), cell_text(g.gene.clone())))
            .child(cell(
                Some(90.0),
                cell_text(g.mean_cq.map_or_else(|| "–".into(), |c| qpcr_half_up(c, 2)))
                    .text_right(),
            ));
        for group in &others {
            let shift = g.shifts.iter().find(|(n, _)| n == group).map(|s| s.1);
            let text = cell_text(shift.map_or_else(|| "–".into(), signed)).text_right();
            let text = if shift.is_some_and(|s| s.abs() > 0.5) {
                text.text_color(p.warn)
            } else {
                text
            };
            line_row = line_row.child(cell(Some(140.0), text));
        }
        let gene = g.gene.clone();
        let use_it = d.act(move |wb| wb.qpcr_reference_use(gene.clone(), true));
        let gene = g.gene.clone();
        let drop_it = d.act(move |wb| wb.qpcr_reference_use(gene.clone(), false));
        line_row = line_row
            .child(cell(
                Some(110.0),
                cell_text(g.m.map_or_else(|| "–".into(), |m| qpcr_half_up(m, 2))).text_right(),
            ))
            .child(
                cell(
                    Some(50.0),
                    tick(
                        Some(g.used),
                        !page.g.sending,
                        &format!("Use {}", g.gene),
                        move |on| {
                            if on { use_it() } else { drop_it() }
                        },
                    )
                    .test_id(&format!("qpcr-reference-use-{i}")),
                )
                .child(yes_no(g.used)),
            );
        table = table.child(line_row);
    }
    results = results.child(table);
    if r.genes.len() >= 2 {
        results = results.child(muted(format!(
            "Shift: how far the gene’s Cq moves between {reference} and the group, measured against the other {} reference {}, in cycles.",
            if r.genes.len() == 2 { "".to_string() } else { number_word(r.genes.len() - 1) },
            if r.genes.len() == 2 { "gene" } else { "genes" }
        ).replace("the other  reference", "the other reference")));
    }
    let mut notes = column().gap(px(look::GAP_6)).child(notes_head(&r.checks));
    notes = check_lines(notes, &r.checks)
        .child(card("What this guards against", 460.0).child(line(GUARDS, p.muted)))
        .child(card("With only one reference gene", 460.0).child(line(ONE_GENE, p.muted)))
        .child(look_at_note(look));
    split(page.wide, head, results, notes)
}

pub fn references_footer(page: &Page, d: &Do) -> View {
    let Some(r) = page.qpcr.references.as_ref() else {
        return bar(
            Mark::Note,
            "Continue Replicates and blanks first.".into(),
            Vec::new(),
        );
    };
    let used = r.genes.iter().filter(|g| g.used).count();
    let warned = r.checks.iter().any(|c| c.outcome != GuidedOutcome::Pass);
    let message = match used {
        0 => "Tick at least one reference gene.".to_string(),
        1 => "1 reference gene in use.".to_string(),
        n => format!("{n} reference genes in use."),
    };
    bar(
        if used == 0 {
            Mark::No
        } else if warned {
            Mark::Warn
        } else {
            Mark::Ok
        },
        message,
        vec![button(
            "Continue",
            Kind::Primary,
            used > 0 && !page.g.sending,
            "guided-continue",
            d.act(|wb| wb.qpcr_continue_references()),
        )],
    )
}

// ---- Compare groups -------------------------------------------------------

/// Where the targets' efficiency comes from, as the pills say it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EfficiencyFrom {
    Assumed,
    Standards,
    Typed,
    Mixed,
}

pub fn efficiency_from(page: &Page) -> EfficiencyFrom {
    let used: Vec<&QpcrEfficiency> = page
        .qpcr
        .targets
        .iter()
        .filter(|t| t.kind != QpcrTargetKind::NotUsed)
        .map(|t| &t.efficiency)
        .collect();
    if used.iter().all(|e| matches!(e, QpcrEfficiency::Assumed)) {
        EfficiencyFrom::Assumed
    } else if used.iter().all(|e| matches!(e, QpcrEfficiency::Standards)) {
        EfficiencyFrom::Standards
    } else if used
        .iter()
        .all(|e| matches!(e, QpcrEfficiency::Typed { .. }))
    {
        EfficiencyFrom::Typed
    } else {
        EfficiencyFrom::Mixed
    }
}

/// One row of the fold changes' table, from R's rows.
pub struct FoldRow {
    pub target: String,
    pub comparison: String,
    pub doublings: Option<f64>,
    pub fold: Option<f64>,
    pub low: Option<f64>,
    pub high: Option<f64>,
    pub p: Option<f64>,
    pub adjusted: Option<f64>,
}

/// The p columns' heads from the tests that ran: "p (Dunnett’s)" and
/// "p, 3 targets (Holm’s)".
pub fn p_heads(facts: Option<&Value>, what: (&str, &str)) -> (String, String) {
    let rows = facts
        .and_then(|f| f["rows"].as_array())
        .cloned()
        .unwrap_or_default();
    let tests: std::collections::BTreeSet<&str> =
        rows.iter().filter_map(|r| r["test"].as_str()).collect();
    let within = if !tests.is_empty() && tests.iter().all(|t| t.ends_with("Dunnett")) {
        "p (Dunnett’s)"
    } else if !tests.is_empty() && tests.iter().all(|t| t.ends_with("Tukey")) {
        "p (Tukey’s)"
    } else {
        "p"
    };
    let n = rows
        .iter()
        .filter_map(|r| r["target"].as_str())
        .collect::<std::collections::BTreeSet<_>>()
        .len();
    let what = if n == 1 { what.0 } else { what.1 };
    (within.to_string(), format!("p, {n} {what} (Holm’s)"))
}

pub fn fold_rows(facts: &Value) -> Vec<FoldRow> {
    let number = |row: &Value, key: &str| row[key].as_f64().filter(|x| x.is_finite());
    facts["rows"]
        .as_array()
        .map(|rows| {
            rows.iter()
                .map(|row| FoldRow {
                    target: row["target"].as_str().unwrap_or_default().to_string(),
                    comparison: row["comparison"].as_str().unwrap_or_default().to_string(),
                    doublings: number(row, "doublings"),
                    fold: number(row, "fold_change"),
                    low: number(row, "fold_low"),
                    high: number(row, "fold_high"),
                    p: number(row, "p"),
                    adjusted: number(row, "p_adjusted"),
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn compare_body(page: &Page, d: &Do, figures: Option<View>, history: Option<View>) -> View {
    let p = gp();
    let step = step_of(page, GuidedStepId::CompareGroups);
    let reference = step
        .and_then(|s| s.facts["reference"].as_str().map(str::to_string))
        .or_else(|| {
            page.qpcr
                .references
                .as_ref()
                .and_then(|r| r.reference_group.clone())
        })
        .unwrap_or_else(|| "the reference group".into());
    let wells = page
        .qpcr
        .checks
        .as_ref()
        .and_then(|c| {
            let n = c.spreads.first()?.wells;
            Some(n)
        })
        .unwrap_or(3);
    let samples = super::answer::groups(page.analysis, Some(&reference)).1;
    let per_group = {
        let (levels, pairs) = (
            super::answer::groups(page.analysis, Some(&reference)).0,
            &samples,
        );
        let counts: Vec<usize> = levels
            .iter()
            .map(|g| pairs.iter().filter(|(_, x)| x == g).count())
            .collect();
        counts
            .first()
            .copied()
            .filter(|n| counts.iter().all(|c| c == n))
    };
    let explained = match per_group {
        Some(n) => format!(
            "Each target against the reference genes in every sample, then each group against {reference}. A sample’s {wells} wells are averaged first, so a group of {n} samples is {n} values."
        ),
        None => format!(
            "Each target against the reference genes in every sample, then each group against {reference}. A sample’s wells are averaged first, so each sample is one value."
        ),
    };
    let head = column()
        .gap(px(look::GAP_8))
        .child(title("Compare groups"))
        .child(prose(explained));
    let mut results = column().gap(px(look::GAP_8));
    if let Some(error) = &page.g.error {
        results = results.child(line(error.clone(), p.err).max_w(px(760.0)));
    }
    // Out of date, its older figures and numbers go: its last run ended
    // before its figures were drawn, or an earlier step changed.
    let ran = step.is_some_and(|s| !s.requests.is_empty() && finished(s.status));
    if let Some(sentence) = step.and_then(|s| s.sentence.clone()).filter(|_| ran) {
        results = results.child(t(sentence).max_w(px(960.0)));
    }
    // Efficiency, as the pills say it (Q1027): changed in Targets.
    let from = efficiency_from(page);
    let standards = page.qpcr.targets.iter().any(|t| t.standards.is_some());
    let to_targets = d.act(|wb| wb.update_quick(|q| q.step_open = Some(GuidedStepId::Targets)));
    let mut pills = row()
        .gap(px(look::GAP_6))
        .items_center()
        .test_id("qpcr-efficiency")
        .child(t("Efficiency"));
    for (label, which) in [
        ("100% for every target", EfficiencyFrom::Assumed),
        ("From my standards", EfficiencyFrom::Standards),
        ("Typed in", EfficiencyFrom::Typed),
    ] {
        let go = to_targets.clone();
        pills = pills.child(pill(label, from == which, move || go()));
    }
    if !standards {
        pills = pills.child(muted("No dilution series was on these plates."));
    }
    results = results.child(pills);
    if let Some(chosen) = page.g.changing.as_ref() {
        results = results.child(change_panel(page, d, chosen));
    }
    if let Some(figures) = figures.filter(|_| ran) {
        results = results.child(figures);
    }
    let rows = step.map(|s| fold_rows(&s.facts)).unwrap_or_default();
    if ran && !rows.is_empty() {
        // The engine's column names (`p2-qpcr-compare`): the test inside a
        // target, then Holm's across the targets.
        let facts = step.map(|s| &s.facts);
        let (within, across) = p_heads(facts, ("target", "targets"));
        let mut table = table_box().w_full().max_w(px(1100.0)).child(
            table_row(true, false)
                .child(cell(Some(120.0), bold("Target")))
                .child(cell(None, bold("Comparison")))
                .child(cell(Some(90.0), bold("Doublings").text_right()))
                .child(cell(Some(100.0), bold("Fold change").text_right()))
                .child(cell(Some(120.0), bold("95% interval").text_right()))
                .child(cell(Some(110.0), bold(within).text_right()))
                .child(cell(Some(170.0), bold(across).text_right())),
        );
        for (i, r) in rows.iter().enumerate() {
            table = table.child(
                table_row(false, i % 2 == 1)
                    .test_id(&format!("qpcr-fold-{i}"))
                    .child(cell(Some(120.0), cell_text(r.target.clone())))
                    .child(cell(None, cell_text(r.comparison.clone())))
                    .child(cell(
                        Some(90.0),
                        cell_text(r.doublings.map_or_else(|| "–".into(), signed)).text_right(),
                    ))
                    .child(cell(
                        Some(100.0),
                        cell_text(r.fold.map_or_else(|| "–".into(), fold)).text_right(),
                    ))
                    .child(cell(
                        Some(120.0),
                        cell_text(match (r.low, r.high) {
                            (Some(l), Some(h)) => format!("{} to {}", fold(l), fold(h)),
                            _ => "–".into(),
                        })
                        .text_right(),
                    ))
                    .child(cell(
                        Some(110.0),
                        cell_text(r.p.map_or_else(|| "–".into(), p_value)).text_right(),
                    ))
                    .child(cell(
                        Some(170.0),
                        cell_text(r.adjusted.map_or_else(|| "–".into(), p_value)).text_right(),
                    )),
            );
        }
        results = results.child(table);
        if let Some(s) = step {
            let folder = sandhill_proto::QPCR_FOLD_CHANGES
                .rsplit_once('/')
                .map_or("results", |(dir, _)| dir);
            results = results.children(crate::quick::guided::images::view::explore_this_table(
                d,
                &s.facts,
                folder,
                "RT-qPCR",
                "Relative expression",
                samples.len(),
            ));
        }
    } else if !ran {
        results = results.child(muted(
            "Compare the groups: the tests and figures are run in R from each sample’s relative expression.",
        ));
    }
    let checks: Vec<GuidedCheck> = step.map(|s| s.checks.clone()).unwrap_or_default();
    let mut notes = column().gap(px(look::GAP_6));
    if ran {
        notes = check_lines(notes.child(notes_head(&checks)), &checks)
            .child(look_at_note(COMPARE_LOOK));
    }
    notes = notes.children(history);
    split(page.wide, head, results, notes)
}

/// Change…: the reference group, matched samples, and which comparisons.
fn change_panel(page: &Page, d: &Do, chosen: &ImageComparison) -> View {
    let (levels, _) = super::answer::groups(page.analysis, chosen.reference.as_deref());
    let reference = levels.first().cloned().unwrap_or_default();
    let groups = levels
        .iter()
        .map(|g| {
            let pick = g.clone();
            (
                g.clone(),
                *g == reference,
                d.act(move |wb| {
                    let pick = pick.clone();
                    wb.qpcr_change(move |c| {
                        c.reference = Some(pick);
                        c.pairs.clear();
                    })
                }),
            )
        })
        .collect();
    let matched = page.qpcr.samples.batch_factor.as_ref().is_some();
    let tests: Vec<(String, bool, Act)> = [
        (
            "Independent samples (Welch’s t-test or ANOVA)",
            ImageGroupTest::Automatic,
        ),
        ("Matched pairs (the paired t-test)", ImageGroupTest::Paired),
        ("Matched by experiment (blocks)", ImageGroupTest::Blocked),
    ]
    .into_iter()
    .filter(|(_, test)| matched || *test == ImageGroupTest::Automatic)
    .map(|(label, test)| {
        (
            label.to_string(),
            chosen.test == test,
            d.act(move |wb| wb.qpcr_change(move |c| c.test = test)),
        )
    })
    .collect();
    let test_label = match chosen.test {
        ImageGroupTest::Paired => "Matched pairs (the paired t-test)",
        ImageGroupTest::Blocked => "Matched by experiment (blocks)",
        _ => "Independent samples (Welch’s t-test or ANOVA)",
    };
    let every_pair = !chosen.pairs.is_empty();
    let pairs_of = {
        let levels = levels.clone();
        move || -> Vec<[String; 2]> {
            let mut out = Vec::new();
            for (i, a) in levels.iter().enumerate() {
                for b in &levels[i + 1..] {
                    out.push([a.clone(), b.clone()]);
                }
            }
            out
        }
    };
    let all_pairs = pairs_of();
    let which = vec![
        (
            format!("Each group against {reference} (Dunnett’s)"),
            !every_pair,
            d.act(|wb| wb.qpcr_change(|c| c.pairs.clear())),
        ),
        (
            "Every pair of groups (Tukey’s)".to_string(),
            every_pair,
            d.act(move |wb| {
                let pairs = all_pairs.clone();
                wb.qpcr_change(move |c| c.pairs = pairs)
            }),
        ),
    ];
    let cancel = d.act(|wb| wb.qpcr_change_open(false));
    look::on_escape({
        let cancel = cancel.clone();
        move || cancel()
    });
    card("Change the comparison", 620.0)
        .test_id("qpcr-change")
        .child(
            row()
                .gap(px(look::GAP_8))
                .items_center()
                .child(t("Against").w(px(110.0)))
                .child(dropdown(&reference, 360.0, "qpcr-change-reference", groups)),
        )
        .child(
            row()
                .gap(px(look::GAP_8))
                .items_center()
                .child(t("Samples").w(px(110.0)))
                .child(dropdown(test_label, 360.0, "qpcr-change-test", tests)),
        )
        .child(
            row()
                .gap(px(look::GAP_8))
                .items_center()
                .child(t("Compare").w(px(110.0)))
                .child(dropdown(
                    if every_pair {
                        "Every pair of groups (Tukey’s)".to_string()
                    } else {
                        format!("Each group against {reference} (Dunnett’s)")
                    }
                    .as_str(),
                    360.0,
                    "qpcr-change-pairs",
                    which,
                )),
        )
        .child(
            row()
                .gap(px(look::GAP_6))
                .child(view().flex_1())
                .child(button(
                    "Cancel",
                    Kind::Plain,
                    true,
                    "qpcr-change-cancel",
                    cancel,
                ))
                .child(button(
                    "Compare Again",
                    Kind::Primary,
                    !page.g.sending,
                    "qpcr-compare-again",
                    d.act(|wb| wb.qpcr_compare_again()),
                )),
        )
}

pub fn compare_footer(page: &Page, d: &Do) -> View {
    let step = step_of(page, GuidedStepId::CompareGroups);
    let ran = step.is_some_and(|s| {
        !s.requests.is_empty() && matches!(s.status, GuidedStatus::Done | GuidedStatus::Warning)
    });
    if !ran {
        return bar(
            Mark::Note,
            "The tests and figures run in R.".into(),
            vec![button(
                "Compare the Groups",
                Kind::Primary,
                page.qpcr.references.is_some() && !page.g.sending,
                "guided-continue",
                d.act(|wb| wb.qpcr_compare(None)),
            )],
        );
    }
    let step = step.expect("ran");
    let rows = fold_rows(&step.facts);
    let mut targets: Vec<&str> = rows.iter().map(|r| r.target.as_str()).collect();
    targets.dedup();
    let groups = step.facts["levels"].as_array().map_or(0, Vec::len);
    let warnings: Vec<&GuidedCheck> = step
        .checks
        .iter()
        .filter(|c| c.outcome != GuidedOutcome::Pass)
        .collect();
    let mut message = format!(
        "{} {} compared across {} groups.",
        targets.len(),
        if targets.len() == 1 {
            "target"
        } else {
            "targets"
        },
        groups
    );
    match warnings.as_slice() {
        [] => {}
        [one] if one.text.starts_with("Efficiency is taken as 100%") => {
            message.push_str(" 1 warning: the efficiency is assumed.");
        }
        [one] if one.text.starts_with("Only one reference gene") => {
            message.push_str(" 1 warning: one reference gene.");
        }
        [_] => message.push_str(" 1 warning."),
        many => message.push_str(&format!(" {} warnings.", many.len())),
    }
    bar(
        if warnings.is_empty() {
            Mark::Ok
        } else {
            Mark::Warn
        },
        message,
        vec![
            button(
                "Change…",
                Kind::Plain,
                page.g.changing.is_none() && !page.g.sending,
                "qpcr-change-open",
                d.act(|wb| wb.qpcr_change_open(true)),
            ),
            button(
                "Continue",
                Kind::Primary,
                !page.g.sending,
                "guided-continue",
                d.act(|wb| wb.qpcr_continue_compare()),
            ),
        ],
    )
}
