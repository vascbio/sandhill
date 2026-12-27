//! Compare groups (drawn as `g-before`, `g-done`, `g-change`, `g-welch`,
//! `g-anova`, `g-rmissing`; questions 515 and 516; on the engine since
//! phase 2, `p2-image-compare` and `p2-image-choose`): each sample gives
//! one value per measure, and the test compares those values with the
//! same tests as Explore a Table and the RT-qPCR Guide. Change… is a page
//! of its own: the suggested test with why, the other tests that fit, the
//! ones that do not and why, and the image's own settings under For
//! images; nothing changes until Use This Test. The result says the test
//! once, the overall tests in one line (never over a bracket, Q1078), and
//! the comparisons in a table. Brightness measures whose settings
//! followed the groups are unticked, with Test Anyway… asked in their row.
//! Every result carries its bleed-through warning (question 510).

use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_proto::bench_samples::{GroupNow, group_now};
use sandhill_proto::{
    GuidedCheck, GuidedOutcome, GuidedStepId, ImageGroupTest, ImageMeasureAdjustment, with_article,
};

use super::super::facts::{self, CompareFacts, ComparisonPlan, MeasureOption, TestRow};
use super::super::{Work, area_facts, run, words};
use super::{
    Act, Actions, Mark, Page, WIDE, bar, makes, mark_line, muted, plain_bar, running_footer, split,
};
use crate::look;
use crate::quick::guided::reads::view::{tick, title, top};
use crate::quick::guided::view::{
    bold, check_line, column, look_at_note, plot_grid, prose, r_words_of, row, t, with_r_words,
};
use crate::quick::view::{field, gp, line, pill, small_button};
use crate::welcome::widgets::Kind;

fn explained(page: &Page) -> Text {
    prose(format!(
        "Each sample gives one value per measure: its fields are pooled first, so people count as people, not as {}. The test compares those values.",
        if area_facts::measured(page.analysis).cells {
            "cells"
        } else {
            "fields"
        }
    ))
}

const MAKES: &[(&str, &[(&str, &str)])] = &[
    (
        "Plots",
        &[(
            "A SuperPlot per measure",
            "Each field a faint dot, each sample a large one: it shows the test used the samples.",
        )],
    ),
    (
        "Tables",
        &[
            (
                "Per sample",
                "One row per sample, one column per measure (samples.csv).",
            ),
            (
                "For Prism",
                "Each measure with the groups as columns, ready to paste into Prism.",
            ),
            (
                "Comparisons",
                "Each test with its effect, confidence interval and p-values (comparisons.csv).",
            ),
        ],
    ),
];

/// What must be saved first, if anything: Positive cells' lines (unless
/// the cell steps are skipped or no marker is counted), and Positive
/// areas' lines when areas or vessels are measured.
fn waiting(page: &Page) -> Option<&'static str> {
    let done = |id| crate::quick::guided::finished(page.status(id));
    let cells = super::super::skipped(page.analysis, GuidedStepId::PositiveCells).is_some()
        || done(GuidedStepId::PositiveCells)
        || (done(GuidedStepId::CheckCells)
            && facts::channels(page.analysis)
                .positive_cells
                .is_some_and(|m| m.is_empty()));
    if !cells {
        return Some("Save the lines in Positive cells first: the shares come from them.");
    }
    let areas = area_facts::area_markers(page.analysis).is_some_and(|m| !m.is_empty());
    (areas && !done(GuidedStepId::PositiveAreas)).then_some(
        if area_facts::measured(page.analysis).vessels {
            "Save the lines in Positive areas first: the areas and vessels come from them."
        } else {
            "Save the lines in Positive areas first: the areas come from them."
        },
    )
}

/// The regions' choices, from the plan (question 541).
fn region_options(page: &Page, plan: &ComparisonPlan) -> facts::RegionOptions {
    let order: Vec<String> = area_facts::regions(page.analysis)
        .into_iter()
        .filter(|r| !r.exclude)
        .map(|r| r.name)
        .collect();
    facts::region_options(
        &order,
        &facts::group_names(page.imaging),
        &plan.region_groups,
    )
}

/// "CD31’s detector gain followed the groups", from the caution's
/// sentences (question 548).
pub fn caution_short(w: &str) -> String {
    let parts: Vec<&str> = w
        .split(". ")
        .map(|s| s.trim().trim_end_matches('.'))
        .filter(|s| s.contains("followed the groups"))
        .collect();
    if parts.is_empty() {
        w.trim().trim_end_matches('.').to_string()
    } else {
        parts.join("; ")
    }
}

/// How many samples are kept, and the groups they make.
fn groups(page: &Page) -> (usize, Vec<String>) {
    let kept = page.imaging.samples.rows.iter().filter(|r| r.keep);
    (kept.count(), facts::group_names(page.imaging))
}

/// The group Dunnett's test compares the others with, which `compare.R`
/// takes: the first in Your samples (the app names no other).
fn control_group(page: &Page) -> Option<String> {
    page.imaging.groups().first().map(|g| (*g).to_owned())
}

/// The control is another group than the one the last comparison was with,
/// not the same one under a new name.
fn another_control(page: &Page) -> Option<String> {
    let last = facts::compare(page.analysis).control?;
    let now = control_group(page)?;
    let samples = page.imaging.bench_samples();
    let same = match group_now(&page.imaging.compared, &samples, &last) {
        GroupNow::Renamed(name) => name == now,
        _ => last == now,
    };
    (!same).then(|| {
        format!(
            "The control group is {now} now, the first in Your samples. The last comparison was with {last}."
        )
    })
}

/// The pairs picked in Change… that can't be compared: one of their groups
/// has no samples now, or its samples went to several groups.
fn pairs_gone(page: &Page) -> Option<String> {
    let engine = &page.g.cells.engine;
    let there = engine.pairs_there(page.imaging);
    if engine.compare != sandhill_proto::CompareWith::Pairs || there.len() == engine.pairs.len() {
        return None;
    }
    let groups = page.imaging.groups();
    let gone = engine.pairs.iter().filter(|pair| !there.contains(pair));
    let missing: std::collections::BTreeSet<&str> = gone
        .clone()
        .flatten()
        .map(String::as_str)
        .filter(|group| !groups.contains(group))
        .collect();
    let pairs: Vec<String> = gone.map(|[a, b]| format!("{b} with {a}")).collect();
    let pairs: Vec<&str> = pairs.iter().map(String::as_str).collect();
    let mut said = format!(
        "{}, picked in Change…, can’t be compared: no sample is in {} now.",
        words::and_list(&pairs),
        missing.into_iter().collect::<Vec<_>>().join(" or ")
    );
    if there.is_empty()
        && let Some(control) = control_group(page)
    {
        said.push_str(&format!(" Each group is compared with {control}."));
    }
    Some(said)
}

/// "Dunnett’s test of each group against Vehicle".
fn dunnett_words(page: &Page) -> String {
    if page.g.cells.engine.compare == sandhill_proto::CompareWith::EveryPair {
        return "Tukey’s test of every pair".to_string();
    }
    match control_group(page) {
        Some(g) => format!("Dunnett’s test of each group against {g}, the first in Your samples"),
        None => "Dunnett’s test of each group against the first in Your samples".to_string(),
    }
}

/// "each group against Vehicle", or "every pair".
fn against_words(page: &Page) -> String {
    if page.g.cells.engine.compare == sandhill_proto::CompareWith::EveryPair {
        return "every pair".to_string();
    }
    match control_group(page) {
        Some(g) => format!("each group against {g}"),
        None => "each group against the first".to_string(),
    }
}

/// What the test will be, in words (question 515).
pub fn test_sentence(page: &Page, test: ImageGroupTest) -> String {
    let (samples, names) = groups(page);
    let paired = page.imaging.samples.batch_factor.clone();
    let unit = match page.imaging.samples.unit {
        Some(sandhill_proto::ImageSampleUnit::Person) => ("person", "people"),
        Some(sandhill_proto::ImageSampleUnit::Animal) => ("animal", "animals"),
        Some(sandhill_proto::ImageSampleUnit::IndependentExperiment) => {
            ("experiment", "experiments")
        }
        None => ("sample", "samples"),
    };
    let which = match names.as_slice() {
        [] => "the groups".to_string(),
        [a, b] => format!("{b} with {a}"),
        _ => format!("{} groups ({})", names.len(), names.join(", ")),
    };
    // A test picked from Explore's list in Change… (phase 2).
    let picked = page.g.cells.engine.test.and_then(|t| {
        use sandhill_proto::GroupTest as G;
        Some(match t {
            G::WelchAnova => format!(
                "Welch’s ANOVA runs, then {} by {}.",
                against_words(page),
                if page.g.cells.engine.compare == sandhill_proto::CompareWith::EveryPair {
                    "the Games–Howell test"
                } else {
                    "Dunnett’s T3"
                }
            ),
            G::Kruskal => format!(
                "The Kruskal–Wallis test runs, then {} by Dunn’s test with Holm’s adjustment.",
                against_words(page)
            ),
            G::Friedman => format!(
                "Friedman’s test runs, then {} by the ranks inside each experiment, with Holm’s adjustment.",
                against_words(page)
            ),
            G::Student => "Student’s t-test runs.".to_string(),
            G::MannWhitney => "The Mann–Whitney test runs.".to_string(),
            G::Wilcoxon => "Wilcoxon’s signed-rank test runs on the pairs.".to_string(),
            G::Anova | G::Mixed => return None,
        })
    });
    let how = match (test, names.len(), paired.as_deref()) {
        _ if picked.is_some() && test != ImageGroupTest::MixedModel => picked.clone().unwrap_or_default(),
        (ImageGroupTest::RankSum, 2, Some(_)) => {
            "Wilcoxon’s signed-rank test runs on the pairs.".to_string()
        }
        (ImageGroupTest::RankSum, 2, None) => "The Mann–Whitney test runs.".to_string(),
        // Three groups or more (Q1078, the engine): Kruskal–Wallis, or
        // Friedman's with pairs, then each pair with Holm's.
        (ImageGroupTest::RankSum, _, Some(f)) => format!(
            "Friedman’s test runs, then {} by the ranks inside each {f}, with Holm’s adjustment.",
            against_words(page)
        ),
        (ImageGroupTest::RankSum, _, None) => format!(
            "The Kruskal–Wallis test runs, then {} by Dunn’s test with Holm’s adjustment.",
            against_words(page)
        ),
        (ImageGroupTest::MixedModel, _, _) => {
            "Every field is kept, with the sample as a group: a mixed model, worked out with nlme from the Statistics kit.".to_string()
        }
        (_, 2, Some(f)) => format!(
            "Each {}’s samples are a pair ({f}, from Your samples), so the paired t-test runs.",
            unit.0
        ),
        (_, 2, None) => {
            "No pairs, so Welch’s t-test runs: it doesn’t assume both groups vary alike."
                .to_string()
        }
        (_, n, Some(f)) if n >= 3 => format!(
            "The groups are matched by {f}, so an ANOVA with {f} as a block runs, then {}.",
            dunnett_words(page)
        ),
        (_, n, None) if n >= 3 => {
            format!("A one-way ANOVA runs, then {}.", dunnett_words(page))
        }
        _ => "Say which column is the group in Your samples.".to_string(),
    };
    format!(
        "Compares {which} in {}. {how}",
        words::n(samples, "sample", "samples")
    )
}

pub fn compare_body(page: &Page, a: &Actions, history: Option<View>) -> View {
    let p = gp();
    let c = &page.g.cells;
    let mut body = column()
        .gap(px(look::GAP_8))
        .test_id("compare-groups")
        .child(title("Compare groups"));
    if let Some(error) = &page.g.error {
        body = body.child(line(error.clone(), p.err).max_w(px(WIDE)));
    }
    if let Some(first) = waiting(page) {
        return body.child(explained(page)).child(muted(first));
    }
    if page.g.running(Work::Compare) {
        let progress = page
            .g
            .running
            .as_ref()
            .and_then(|r| run::progress_line(&r.job.output))
            .unwrap_or_else(|| "Starting R…".into());
        return body
            .child(explained(page))
            .child(mark_line(Mark::Busy, progress, false))
            .child(muted(
                "You can go on meanwhile: Sandhill tells you when the groups are compared.",
            ));
    }
    // Change… is a page of its own (`p2-image-choose`).
    if c.compare_change && c.draft.is_some() {
        return choose_page(page, a);
    }
    if let Some((Work::Compare, log)) = &page.g.failed {
        body = body.child(failure(page, a, log));
    }
    let done = facts::compare(page.analysis);
    let step = facts::step_of(page.analysis, GuidedStepId::CompareGroups);
    if !done.tests.is_empty() && !c.compare_change {
        return results(page, a, &done, step, body, history);
    }
    body = body.child(explained(page)).child(
        t(test_sentence(page, c.test))
            .max_w(px(WIDE))
            .test_id("compare-sentence"),
    );
    for (said, id) in [
        (another_control(page), "compare-another-control"),
        (pairs_gone(page), "compare-pairs-gone"),
    ] {
        body = body.children(said.map(|said| mark_line(Mark::Warn, said, true).test_id(id)));
    }
    if let Some(Ok(plan)) = &c.plan {
        let options = region_options(page, plan);
        let (pairs, _) =
            facts::region_choice(&options, c.region_pairs.as_deref(), &c.within_regions);
        let samples = options
            .pairs
            .iter()
            .filter(|o| pairs.iter().any(|p| p[0] == o.a && p[1] == o.b))
            .map(|o| o.samples)
            .max();
        if let Some(n) = samples {
            body = body.child(
                t(format!(
                    "Regions are compared within the {}, paired by sample.",
                    words::n(n, "sample that has them", "samples that have them")
                ))
                .max_w(px(WIDE)),
            );
        }
    }
    let body = match &c.plan {
        None => body.child(muted("Reading what can be compared…")),
        Some(Err(err)) => {
            let again = a.cells.act(|wb| wb.images_compare_plan());
            body.child(line(format!("The measures couldn’t be read: {err}"), p.err).max_w(px(WIDE)))
                .child(
                    small_button("Try Again", Kind::Plain, true, move || again())
                        .test_id("compare-retry"),
                )
        }
        Some(Ok(plan)) => body
            .child(measures(page, a, plan))
            .child(muted(format!(
                "{} across the {} ticked. Every measure is also in the tables, ticked or not. {}",
                match c.adjustment {
                    ImageMeasureAdjustment::Holm => "Holm’s adjustment",
                    ImageMeasureAdjustment::None => "No adjustment",
                },
                words::n(
                    c.measures.as_ref().map_or(0, Vec::len),
                    "measure",
                    "measures"
                ),
                if groups(page).1.len() < 3 {
                    "The rank tests and every field with the sample as a group are in Change…."
                } else {
                    "Every field with the sample as a group is in Change…."
                }
            )))
            .child(muted(format!(
                "Runs in this analysis’s R with {}.",
                words::and_list(
                    &plan
                        .r_packages
                        .iter()
                        .map(String::as_str)
                        .collect::<Vec<_>>()
                )
            )))
            .child(makes(MAKES)),
    };
    body.children(history)
}

/// The measures, ticked or not; a brightness measure asks first
/// (question 516). With areas measured they are grouped as Cells and
/// Areas and vessels, then the Regions (questions 541 and 548).
fn measures(page: &Page, a: &Actions, plan: &ComparisonPlan) -> View {
    let c = &page.g.cells;
    let mut list = column()
        .gap(px(look::GAP_4))
        .max_w(px(WIDE + 120.0))
        .test_id("compare-measures");
    let areas = plan.measures.iter().any(MeasureOption::is_area);
    let head = |s: &str| t(s.to_string()).font_weight(FontWeight::MEDIUM);
    if !areas {
        list = list.child(head("Measures"));
    }
    let areas_named = if area_facts::measured(page.analysis).vessels {
        "Areas and vessels"
    } else {
        "Areas"
    };
    for (section, of_areas) in [("Cells", false), (areas_named, true)] {
        let rows: Vec<&MeasureOption> = plan
            .measures
            .iter()
            .filter(|m| m.is_area() == of_areas)
            .collect();
        if rows.is_empty() {
            continue;
        }
        if areas {
            list = list.child(head(section));
        }
        for m in rows {
            list = list.child(if c.anyway_asked.as_deref() == Some(m.id.as_str()) {
                anyway_row(a, m)
            } else {
                measure_row(page, a, m)
            });
        }
    }
    let options = region_options(page, plan);
    if !options.pairs.is_empty() || !options.within.is_empty() {
        list = list
            .child(head("Regions"))
            .child(regions(page, a, &options));
    }
    list
}

/// One measure's row: its tick, name, and why it is unticked or what its
/// result carries.
fn measure_row(page: &Page, a: &Actions, m: &MeasureOption) -> View {
    let p = gp();
    let c = &page.g.cells;
    let on = c.measures.as_ref().is_some_and(|t| t.contains(&m.id));
    let anyway = c.test_anyway.contains(&m.id);
    let id = m.id.clone();
    let needs = m.requires_confirmation && !anyway;
    let set = a
        .cells
        .with(move |wb, on: bool| wb.images_tick_measure(id.clone(), on, false));
    let ask_id = m.id.clone();
    let ask = a.cells.act(move |wb| {
        let id = ask_id.clone();
        wb.guide.images.update(|g| g.cells.anyway_asked = Some(id));
    });
    let caution = m
        .acquisition_warning
        .as_deref()
        .filter(|w| !w.trim().is_empty());
    let note = match (&m.reason, on, anyway, caution) {
        (Some(r), true, true, _) => format!("Tested anyway: its result carries “{r}”."),
        (Some(r), _, _, _) if m.requires_confirmation => format!("Not ticked: {r}"),
        (Some(r), _, _, _) => r.clone(),
        (None, _, _, Some(w)) => format!("{}: the result carries the warning.", caution_short(w)),
        (None, _, _, None) => String::new(),
    };
    let warn = m.requires_confirmation || caution.is_some();
    let mut r = view()
        .flex_row()
        .items_start()
        .gap(px(look::GAP_8))
        .child(tick(Some(on), !needs || on, &m.label, move |v| set(v)))
        .child(
            t(m.label.clone())
                .w(px(240.0))
                .flex_none()
                .text_color(if on { p.text } else { p.muted }),
        )
        .child(
            line(note, if warn { p.warn } else { p.muted })
                .flex_1()
                .min_w(px(0.0)),
        );
    if needs && !on {
        r = r.child(
            small_button("Test Anyway…", Kind::Plain, true, move || ask())
                .test_id(&format!("compare-anyway-{}", m.id)),
        );
    }
    r
}

/// The Regions: two named regions within the same samples, the groups on
/// the whole tissue as before, and inside a region every group has
/// (question 541, drawn as `r-compare`).
fn regions(page: &Page, a: &Actions, options: &facts::RegionOptions) -> View {
    let p = gp();
    let c = &page.g.cells;
    let (pairs, within) =
        facts::region_choice(options, c.region_pairs.as_deref(), &c.within_regions);
    let groups = facts::group_names(page.imaging);
    let groups_words = match groups.as_slice() {
        [a, b] => format!("{b} against {a}"),
        [] | [_] => "The groups".to_string(),
        _ => format!("The {} groups", groups.len()),
    };
    let row_of =
        |on: Option<bool>, usable: bool, label: String, note: String, set: Box<dyn Fn(bool)>| {
            view()
                .flex_row()
                .items_start()
                .gap(px(look::GAP_8))
                .child(tick(on, usable, &label, set))
                .child(
                    t(label.clone())
                        .w(px(240.0))
                        .flex_none()
                        .text_color(if on == Some(true) { p.text } else { p.muted }),
                )
                .child(line(note, p.muted).flex_1().min_w(px(0.0)))
        };
    let mut list = column().gap(px(look::GAP_4)).test_id("compare-regions");
    for o in &options.pairs {
        let pair = [o.a.clone(), o.b.clone()];
        let on = pairs.contains(&pair);
        let set = a
            .cells
            .with(move |wb, on: bool| wb.images_region_pair(pair.clone(), on));
        list = list.child(row_of(
            Some(on),
            true,
            format!("{} region against {}", o.a, o.b),
            format!(
                "The ticked measures, within the {}, each sample its own pair.",
                words::n(o.samples, "sample that has both", "samples that have both")
            ),
            Box::new(move |v| set(v)),
        ));
    }
    if groups.len() >= 2 {
        list = list.child(row_of(
            Some(true),
            false,
            format!("{groups_words}, whole tissue"),
            "As before.".into(),
            Box::new(|_| {}),
        ));
        for r in &options.within {
            let on = within.contains(r);
            let region = r.clone();
            let set = a
                .cells
                .with(move |wb, on: bool| wb.images_within_region(region.clone(), on));
            list = list.child(row_of(
                Some(on),
                true,
                format!("{groups_words}, within {r}"),
                "Offered because every group has this region.".into(),
                Box::new(move |v| set(v)),
            ));
        }
        if !options.without.is_empty() {
            list = list.child(muted(format!(
                "{} samples have no regions: {} stays on the whole tissue.",
                words::and_list(
                    &options
                        .without
                        .iter()
                        .map(String::as_str)
                        .collect::<Vec<_>>()
                ),
                groups_words
            )));
        }
    }
    list
}

/// "Test CD31 brightness anyway?", in the measure's row; Escape is Cancel.
fn anyway_row(a: &Actions, m: &MeasureOption) -> View {
    let p = gp();
    let cancel = a
        .cells
        .act(|wb| wb.guide.images.update(|g| g.cells.anyway_asked = None));
    let id = m.id.clone();
    let go = a
        .cells
        .act(move |wb| wb.images_tick_measure(id.clone(), true, true));
    look::on_escape({
        let cancel = cancel.clone();
        move || cancel()
    });
    row()
        .px(px(look::GAP_6))
        .py(px(look::GAP_4))
        .bg(p.ink(look::ROW_HOVER))
        .rounded(px(look::CONTROL_RADIUS))
        .child(t(format!("Test {} anyway?", m.label)).font_weight(FontWeight::SEMIBOLD))
        .child(line(
            "Its result and the report carry the reason it was unticked.",
            p.muted,
        ))
        .child(
            small_button("Cancel", Kind::Plain, true, move || cancel())
                .test_id("compare-anyway-cancel"),
        )
        .child(
            small_button("Test Anyway", Kind::Primary, true, move || go())
                .test_id("compare-anyway-confirm"),
        )
}

/// The kept samples' unit: ("coverslip", "coverslips") and the like.
fn unit(page: &Page) -> (&'static str, &'static str) {
    match page.imaging.samples.unit {
        Some(sandhill_proto::ImageSampleUnit::Person) => ("person", "people"),
        Some(sandhill_proto::ImageSampleUnit::Animal) => ("animal", "animals"),
        Some(sandhill_proto::ImageSampleUnit::IndependentExperiment) => {
            ("experiment", "experiments")
        }
        None => ("sample", "samples"),
    }
}

/// The groups in Your samples' order, each with its kept samples and
/// their usable fields; and the matched experiments, if any.
fn design(page: &Page) -> (Vec<(String, usize, u32)>, usize) {
    let s = &page.imaging.samples;
    let mut out: Vec<(String, usize, u32)> = Vec::new();
    let mut blocks = std::collections::BTreeSet::new();
    let Some(g) = s.group_factor.as_ref() else {
        return (out, 0);
    };
    for r in s.rows.iter().filter(|r| r.keep && r.usable_fields > 0) {
        let Some(name) = r.factors.get(g) else {
            continue;
        };
        if let Some(b) = s.batch_factor.as_ref().and_then(|b| r.factors.get(b)) {
            blocks.insert(b.clone());
        }
        match out.iter_mut().find(|(n, _, _)| n == name) {
            Some(e) => {
                e.1 += 1;
                e.2 += r.usable_fields;
            }
            None => out.push((name.clone(), 1, r.usable_fields)),
        }
    }
    let groups = page.imaging.groups();
    out.sort_by_key(|(name, _, _)| groups.iter().position(|g| g == name));
    (out, blocks.len())
}

/// Change… (`p2-image-choose`): the same tests as Explore a Table and the
/// RT-qPCR and Western blot Guides, picked from what the samples are; the
/// image's own settings under For images. Nothing changes until Use This
/// Test.
fn choose_page(page: &Page, a: &Actions) -> View {
    use crate::quick::measure::view::{choice, note, tag, track};
    use sandhill_proto::{CompareAs, CompareWith, OneRowIs};
    let p = gp();
    let c = &page.g.cells;
    let Some(d) = c.draft.clone() else {
        return view();
    };
    let (unit1, units) = unit(page);
    let one = with_article(unit1);
    let (by_group, blocks) = design(page);
    let names: Vec<String> = by_group.iter().map(|(n, _, _)| n.clone()).collect();
    let k = names.len();
    let samples: usize = by_group.iter().map(|(_, n, _)| n).sum();
    let paired = page.imaging.samples.batch_factor.clone();
    let one_row = if paired.is_some() {
        OneRowIs::Experiment
    } else {
        OneRowIs::Sample
    };
    let control = control_group(page).unwrap_or_else(|| "the first group".into());
    let size = |i: usize| by_group.get(i).map_or(0, |(_, n, _)| *n);
    let rows = if paired.is_some() { blocks } else { size(0) };
    let mut offers = crate::quick::measure::words::choices(
        k,
        one_row,
        d.engine.compare,
        d.engine.pairs.len(),
        d.engine.compare_as,
        &control,
        samples,
        rows,
        (size(0), size(1)),
        false,
    );
    // The image's own reason: the samples are the pools of their fields.
    if let Some((_, n, fields)) = by_group.first() {
        offers.reasons.push(format!(
            "Each {unit1} is the pool of its fields, so the test uses {n} values a group, not {fields} fields."
        ));
    }
    let set = |change: fn(&mut super::super::cells::ImageDraft)| {
        a.cells.act(move |wb| wb.images_draft(change))
    };
    let label = |s: &str| line(s.to_string(), p.muted).w(px(140.0)).flex_none();
    let (to_control, to_every, to_pairs) = (
        set(|d| d.engine.compare = CompareWith::Control),
        set(|d| d.engine.compare = CompareWith::EveryPair),
        set(|d| d.engine.compare = CompareWith::Pairs),
    );
    let compare = row().child(label("Compare")).child(
        track()
            .child(pill(
                &format!("Each group with {control}"),
                d.engine.compare == CompareWith::Control,
                move || to_control(),
            ))
            .child(pill(
                "Every pair",
                d.engine.compare == CompareWith::EveryPair,
                move || to_every(),
            ))
            .children((k > 2).then(|| {
                pill(
                    "Chosen pairs…",
                    d.engine.compare == CompareWith::Pairs,
                    move || to_pairs(),
                )
                .test_id("compare-chosen-pairs")
            })),
    );
    let pairs = (d.engine.compare == CompareWith::Pairs).then(|| {
        let mut r = view()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(look::GAP_8))
            .child(label("Pairs"));
        for (i, x) in names.iter().enumerate() {
            for y in &names[i + 1..] {
                let pair = [x.clone(), y.clone()];
                let on = d.engine.pairs.contains(&pair);
                let flip = a.cells.act(move |wb| {
                    let pair = pair.clone();
                    wb.images_draft(move |d| {
                        if d.engine.pairs.contains(&pair) {
                            d.engine.pairs.retain(|p| *p != pair);
                        } else {
                            d.engine.pairs.push(pair);
                        }
                    })
                });
                r = r.child(crate::welcome::widgets::checkbox(
                    on,
                    &format!("{y} with {x}"),
                    move |_| flip(),
                ));
            }
        }
        r
    });
    let (to_diff, to_ratio) = (
        set(|d| d.engine.compare_as = CompareAs::Differences),
        set(|d| d.engine.compare_as = CompareAs::Ratios),
    );
    let compare_as = row()
        .child(label("As"))
        .child(
            track()
                .child(pill(
                    "Differences, as measured",
                    d.engine.compare_as == CompareAs::Differences,
                    move || to_diff(),
                ))
                .child(pill(
                    "Ratios",
                    d.engine.compare_as == CompareAs::Ratios,
                    move || to_ratio(),
                )),
        )
        .child(line(
            if area_facts::measured(page.analysis).cells {
                "Differences: “how much higher”. For shares of cells, as here."
            } else {
                "Differences: “how much higher”. For shares of tissue, as here."
            },
            p.muted,
        ));
    let suggested_on = d.engine.test.is_none() && d.engine.correction.is_none() && !d.every_field;
    let mut reasons = view().gap(px(look::GAP_2));
    for r in &offers.reasons {
        reasons = reasons.child(
            view()
                .flex_row()
                .gap(px(look::GAP_6))
                .child(t("•").text_color(p.muted))
                .child(t(r.clone()).flex_1().min_w(px(0.0)).text_color(p.muted)),
        );
    }
    let suggest = set(|d| {
        d.engine.test = None;
        d.engine.correction = None;
        d.every_field = false;
    });
    let suggested = view()
        .gap(px(look::GAP_4))
        .p(px(look::GAP_8))
        .rounded(px(look::RADIUS))
        .border(px(if suggested_on { 1.0 } else { look::HAIRLINE }))
        .border_color(if suggested_on { p.text } else { p.line })
        .max_w(px(WIDE))
        .test_id("compare-suggested")
        .on_press(move || suggest())
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_6))
                .child(bold(offers.suggested.clone()))
                .child(tag("Suggested")),
        )
        .child(reasons);
    let mut col = column()
        .gap(px(look::GAP_8))
        .child(compare)
        .children(pairs)
        .child(compare_as)
        .child(suggested)
        .child(bold("Other tests that fit"));
    for (i, offer) in offers.fit.iter().enumerate() {
        let (test, correction) = (offer.test, offer.correction);
        let on = !d.every_field
            && (d.engine.test.is_some() || d.engine.correction.is_some())
            && d.engine.test == test
            && d.engine.correction.as_deref() == correction;
        let pick = a.cells.act(move |wb| {
            wb.images_draft(move |d| {
                d.every_field = false;
                d.engine.test = test;
                d.engine.correction = correction.map(String::from);
            })
        });
        col = col.child(choice(
            on,
            &offer.title,
            &offer.detail,
            Some(std::rc::Rc::new(move || pick())),
            &format!("compare-fit-{i}"),
        ));
    }
    // Every field, with the sample as a grouping (Q1148): nlme's.
    let field_pick = set(|d| {
        d.every_field = true;
        d.engine.test = None;
        d.engine.correction = None;
    });
    // "Needs the Statistics kit" when this analysis's R lacks nlme (phase
    // 5, as `p2-image-choose` drew it).
    let needs_kit = matches!(&c.plan, Some(Ok(plan)) if plan
        .mixed_model_missing
        .as_ref()
        .is_some_and(|missing| !missing.is_empty()));
    col = col.child(choice(
        d.every_field,
        &format!("Every field, with the {unit1} as a grouping (a mixed model)"),
        &format!(
            "{}Keeps every field and lets each {unit1} have its own level. For {units} with very different numbers of fields. Worked out with nlme, from the Statistics kit.",
            if needs_kit { "Needs the Statistics kit: Get the Statistics Kit…, beside. " } else { "" }
        ),
        Some(std::rc::Rc::new(move || field_pick())),
        "compare-every-field",
    ));
    col = col.child(bold("Tests that do not fit, and why"));
    for (i, offer) in offers.misfit.iter().enumerate() {
        col = col.child(choice(
            false,
            &offer.title,
            &offer.detail,
            None,
            &format!("compare-misfit-{i}"),
        ));
    }
    // For images: what a sample needs, and Holm's across the measures.
    let with_cells = cells_found(page.analysis);
    col = col.child(bold("For images"));
    if let Some((fields, cells)) = c.floors {
        col = col.child(
            row()
                .child(label("Fields"))
                .child(
                    field(fields, "")
                        .label("Fields a sample needs")
                        .w(px(56.0))
                        .test_id("compare-min-fields"),
                )
                .child(line(
                    format!("{one} needs at least; fewer gives a warning, never a silent drop"),
                    p.muted,
                )),
        );
        if with_cells {
            col = col.child(
                row()
                    .child(label("Cells"))
                    .child(
                        field(cells, "")
                            .label("Cells a sample needs")
                            .w(px(64.0))
                            .test_id("compare-min-cells"),
                    )
                    .child(line(format!("{one} needs at least"), p.muted)),
            );
        }
    }
    let (holm, none) = (
        set(|d| d.adjustment = ImageMeasureAdjustment::Holm),
        set(|d| d.adjustment = ImageMeasureAdjustment::None),
    );
    col = col.child(
        row()
            .child(label("Measures"))
            .child(
                track()
                    .child(pill(
                        "Holm’s adjustment",
                        d.adjustment == ImageMeasureAdjustment::Holm,
                        move || holm(),
                    ))
                    .child(pill(
                        "No adjustment",
                        d.adjustment == ImageMeasureAdjustment::None,
                        move || none(),
                    )),
            )
            .child(line(
                format!(
                    "across the {}",
                    words::n(
                        c.measures.as_ref().map_or(0, Vec::len),
                        "measure",
                        "measures"
                    )
                ),
                p.muted,
            )),
    );
    col = col.child(
        row()
            .items_start()
            .child(label("Pooled"))
            .child(line(pooling(page.analysis), p.muted).max_w(px(540.0))),
    );
    let head = column()
        .gap(px(look::GAP_4))
        .test_id("compare-change")
        .child(title("Compare groups: the test"))
        .child(prose(
            "The same tests as Explore a Table and the RT-qPCR and Western blot Guides, picked from what your samples are. The other tests that fit are under it, each with when to use it.",
        ));
    let kit = a
        .cells
        .act(|wb| crate::welcome::show_page_on(crate::welcome::Page::Ready, &wb.host));
    let how = match &paired {
        Some(f) => format!("in blocks by {f}"),
        None => "neither".into(),
    };
    let notes = column()
        .gap(px(look::GAP_8))
        .child(note(
            "How Sandhill chose",
            format!(
                "From Your samples and What we compare: how many groups ({k}), whether the {units} are paired or in blocks ({how}), which group the others are compared with ({control}), and whether differences or ratios are asked for."
            ),
        ))
        .child(
            column()
                .gap(px(look::GAP_4))
                .child(note(
                    "The Statistics kit",
                    "emmeans, multcomp, mvtnorm, survival and nlme, installed into this analysis’s R from R and Python. Only the mixed model needs it here; every other test is R’s own or Sandhill’s.",
                ))
                .child(
                    view().flex_row().child(
                        small_button("Get the Statistics Kit…", Kind::Plain, true, move || kit())
                            .test_id("compare-get-kit"),
                    ),
                ),
        )
        .child(note(
            "What changed",
            "Every pair now runs Tukey’s test, three groups or more can take a rank test, and each comparison gets its own bracket in the figure.",
        ));
    split(page.wide, head, col, notes)
}

/// Change…'s footer: Cancel, and Use This Test once a chosen pair is ticked.
fn choose_footer(page: &Page, a: &Actions) -> View {
    let ready = page.g.cells.draft.as_ref().is_some_and(|d| {
        d.engine.compare != sandhill_proto::CompareWith::Pairs || !d.engine.pairs.is_empty()
    });
    let cancel = a.cells.act(|wb| wb.images_compare_change(false));
    let escape = cancel.clone();
    on_key("escape", move |_| escape());
    let busy = page.sending() || page.g.running.is_some();
    let use_test = a.cells.act(|wb| wb.images_compare_use());
    plain_bar(
        if ready {
            "Nothing changes until you choose.".into()
        } else {
            "Tick at least one pair.".into()
        },
        vec![
            small_button("Cancel", Kind::Plain, true, move || cancel())
                .test_id("compare-change-cancel"),
            small_button("Use This Test", Kind::Primary, ready && !busy, move || {
                use_test()
            })
            .test_id("compare-use-test"),
        ],
    )
}

/// Missing R packages, or another stop: the way forward.
fn failure(page: &Page, a: &Actions, log: &str) -> View {
    let p = gp();
    let missing = log
        .lines()
        .find_map(|l| l.split_once("Missing R packages:"))
        .map(|(_, rest)| rest.trim().trim_end_matches('.').to_string());
    match missing {
        Some(list) => {
            // The project's computer's R and Python, as the other guides do.
            let open = a
                .cells
                .act(|wb| crate::welcome::show_page_on(crate::welcome::Page::Ready, &wb.host));
            // Install beside the line: Compare groups runs the project's R
            // as a job, so there is no session to ask (`missing_packages`).
            let install = a.cells.0.as_ref().map(|wb| {
                crate::missing_packages::guide_button(
                    wb,
                    GuidedStepId::CompareGroups,
                    "Compare groups",
                    None,
                    crate::missing_packages::named_missing(log),
                )
            });
            let progress =
                a.cells.0.as_ref().map(|wb| {
                    crate::missing_packages::guide_progress(wb, GuidedStepId::CompareGroups)
                });
            column()
                .gap(px(look::GAP_6))
                .test_id("compare-missing")
                .child(top("Comparing stopped.".into(), None))
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap(px(look::GAP_8))
                        .child(line(format!("Missing R packages: {list}."), p.err))
                        .children(install),
                )
                .child(t(format!(
                    "Install them in the R this analysis uses on {}, then compare again. What was measured in the images stays.",
                    page.device
                )))
                .children(progress)
                .child(
                    small_button("Open R and Python", Kind::Plain, true, move || open())
                        .test_id("compare-open-r")
                        .self_start(),
                )
        }
        None => column()
            .gap(px(look::GAP_4))
            .child(mark_line(
                Mark::No,
                "Comparing stopped before the end.",
                true,
            ))
            .children((!log.is_empty()).then(|| muted(log.to_string()))),
    }
}

/// The longest measure name kept beside its sentence.
const LABEL_BESIDE: usize = 36;

/// The results: a sentence per measure with its warnings, the SuperPlots,
/// the tables, and the notes.
fn results(
    page: &Page,
    a: &Actions,
    done: &CompareFacts,
    step: Option<&sandhill_proto::GuidedStep>,
    head: View,
    history: Option<View>,
) -> View {
    let mut res = column().gap(px(look::GAP_8));
    // What was compared, and what a value is (`p2-image-compare`).
    let (unit1, units) = unit(page);
    let (by_group, _) = design(page);
    let measures = done
        .tests
        .iter()
        .map(|t| t.label.as_str())
        .collect::<std::collections::BTreeSet<_>>()
        .len();
    let what = match page.g.cells.engine.as_run(page.imaging).compare {
        sandhill_proto::CompareWith::EveryPair => "Every pair of groups".to_string(),
        sandhill_proto::CompareWith::Pairs => "The chosen pairs".to_string(),
        sandhill_proto::CompareWith::Control => format!(
            "Each group with {}",
            control_group(page).unwrap_or_else(|| "the first group".into())
        ),
    };
    // At a sentence's start: "An experiment".
    let one = with_article(unit1).replacen('a', "A", 1);
    let pooled = match by_group.first() {
        Some((_, n, fields)) if *n > 0 && (*fields as usize).is_multiple_of(*n) => format!(
            " {one}’s {} fields are pooled first, so a group of {n} {units} is {n} values.",
            *fields as usize / n
        ),
        Some((_, n, _)) => {
            format!(" {one}’s fields are pooled first, so a group of {n} {units} is {n} values.")
        }
        None => String::new(),
    };
    res = res.child(
        muted(format!(
            "{what}, for each of the {}.{pooled}",
            words::n(measures, "measure", "measures")
        ))
        .max_w(px(WIDE))
        .test_id("compare-what"),
    );
    // One line for each measure (the engine's words, phase 2): its
    // comparisons' sentences together, the overall test left to the
    // comparisons table; a test without comparisons keeps its own.
    let mut lines: Vec<TestRow> = Vec::new();
    for test in &done.tests {
        let comparison = !test.comparison.trim().is_empty() && test.test != "Two-way ANOVA";
        if let Some(last) = lines.iter_mut().find(|l| l.label == test.label) {
            if comparison {
                if last.comparison.is_empty() {
                    *last = test.clone();
                } else {
                    last.sentence = format!("{} {}", sentence(last), sentence(test));
                    last.label = test.label.clone();
                }
            }
            continue;
        }
        lines.push(test.clone());
    }
    for test in &lines {
        // A long name (a region's measure) on its own line, so its
        // sentence keeps the width.
        let head = bold(format!("{}:", test.label));
        let line = if test.label.chars().count() > LABEL_BESIDE {
            column()
                .gap(px(look::GAP_2))
                .child(head)
                .child(t(sentence(test)))
        } else {
            view()
                .flex_row()
                .items_start()
                .gap(px(look::GAP_4))
                .child(head.flex_none())
                .child(t(sentence(test)).flex_1().min_w(px(0.0)))
        };
        res = res.child(
            column()
                .gap(px(look::GAP_2))
                .max_w(px(WIDE))
                .child(line)
                .children(test.caution().map(|w| {
                    mark_line(Mark::Warn, format!("{}.", caution_short(w)), true)
                        .test_id("compare-caution")
                }))
                .children(test.bleed_through.iter().map(|b| {
                    mark_line(
                        Mark::Warn,
                        format!("Bleed-through: {}", super::check::bleed_line(b)),
                        true,
                    )
                })),
        );
    }
    // The test, said once, with Change… beside it (`p2-image-compare`).
    let open = a.cells.act(|wb| wb.images_compare_change(true));
    let busy = page.sending() || page.g.running.is_some();
    res = res.child(
        view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_8))
            .max_w(px(WIDE))
            .child(line("Test", gp().muted).flex_shrink_0())
            // Wraps in what Test and Change… leave of the column (Juanjose,
            // 2026-12-23).
            .child(
                bold(test_words(page, done))
                    .flex_shrink(1.0)
                    .min_w(px(0.0))
                    .test_id("compare-test-words"),
            )
            .child(
                small_button("Change…", Kind::Plain, !busy, move || open())
                    .flex_shrink_0()
                    .test_id("compare-test-change"),
            ),
    );
    if let Some(step) = step {
        a.cells.sync_figures(step);
        let superplots = step
            .figures
            .iter()
            .filter(|f| is_superplot(done, &f.file))
            .count();
        let busy = page.sending() || page.g.running.is_some();
        let plots: Vec<_> = step
            .figures
            .iter()
            .filter(|f| is_superplot(done, &f.file))
            .map(|f| {
                // Each figure's name with Options… under it, as drawn.
                let groups = facts::group_names(page.imaging);
                let pressed = (f.label.clone(), f.file.clone(), superplots);
                let open = a
                    .cells
                    .act(move |wb| wb.images_figure_options(Some(pressed.clone()), groups.clone()));
                // As wide as its half of the row, however wide the figure
                // or its name would be (Juanjose, 2026-12-22).
                column()
                    .w_full()
                    .min_w(px(0.0))
                    .gap(px(look::GAP_4))
                    .child(a.cells.figure(GuidedStepId::CompareGroups, f))
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .justify_center()
                            .gap(px(look::GAP_6))
                            .min_w(px(0.0))
                            .child(
                                t(format!("{} by group", f.label))
                                    .flex_shrink(1.0)
                                    .min_w(px(0.0))
                                    .number_of_lines(1)
                                    .text_overflow(nsh_core::EllipsizeMode::Tail),
                            )
                            .child(
                                small_button("Options…", Kind::Plain, !busy, move || open())
                                    .test_id("compare-figure-options"),
                            ),
                    )
            })
            .collect();
        if !plots.is_empty() {
            // The engine draws a bracket for each comparison (Q1078).
            res = res.child(plot_grid(plots));
        }
    }
    // The overall tests in one line, never over a bracket (Q1078).
    let overall: Vec<String> = done
        .tests
        .iter()
        .filter(|t| t.comparison.trim().is_empty() && !t.overall.is_empty())
        .map(|t| format!("{} {}", t.label, t.overall))
        .collect();
    if !overall.is_empty() {
        // The groups compared, from Your samples or else the comparisons.
        let mut k = groups(page).1.len();
        if k == 0 {
            k = done
                .tests
                .iter()
                .filter_map(|t| t.comparison.split_once(" - "))
                .flat_map(|(x, y)| [x, y])
                .collect::<std::collections::BTreeSet<_>>()
                .len();
        }
        res = res.child(
            muted(format!(
                "Among the {} groups: {}.",
                match k {
                    2 => "two".to_string(),
                    3 => "three".to_string(),
                    4 => "four".to_string(),
                    n => n.to_string(),
                },
                overall.join("; ")
            ))
            .max_w(px(WIDE))
            .test_id("compare-overall"),
        );
    }
    if let Some(table) = comparisons_table(page, done) {
        res = res.child(table);
    }
    // Explore This Table (Q1150): the samples in a new Explore session,
    // the design filled in from this Guide; this step's result stays.
    if let Some(table) = done.explore_table.clone() {
        let paired = page.imaging.samples.batch_factor.is_some();
        let control = control_group(page);
        let colours = done.explore_colours.clone();
        // The Guide's own choices from Change… and Options…, so Explore
        // opens with the same test and figure (every field, the mixed
        // model, needs the fields and stays in the Guide).
        let engine = page.g.cells.engine.as_run(page.imaging);
        let figure = page.g.cells.figure.clone();
        let unit = match page.imaging.samples.unit {
            Some(sandhill_proto::ImageSampleUnit::Person) => "person",
            Some(sandhill_proto::ImageSampleUnit::Animal) => "animal",
            Some(sandhill_proto::ImageSampleUnit::IndependentExperiment) => "experiment",
            None => "sample",
        };
        let explore = a.cells.act(move |wb| {
            let Some(project) = wb.project_path() else {
                return;
            };
            let name = project.rsplit('/').next().unwrap_or(&project).to_string();
            let mut facts = sandhill_proto::MeasureFacts::new(Vec::new(), true, false);
            facts.one_row_is = Some(sandhill_proto::Known::told(if paired {
                sandhill_proto::OneRowIs::Experiment
            } else {
                sandhill_proto::OneRowIs::Sample
            }));
            facts.control = control.clone().map(sandhill_proto::Known::told);
            facts.values_name = Some(sandhill_proto::Known::told(format!(
                "Per {unit}, its fields pooled"
            )));
            facts.compare = engine.compare;
            facts.pairs = engine.pairs.clone();
            facts.test = engine.test;
            facts.correction = engine.correction.clone();
            facts.compare_as = engine.compare_as;
            if let Some(f) = &figure {
                facts.options = f.clone();
            }
            if facts.options.colours.is_empty() {
                facts.options.colours = colours.clone();
            }
            facts.from_guide = Some(sandhill_proto::FromGuide {
                guide: "image".into(),
                project: name,
                folder: project.clone(),
                groups_from: "Your samples".into(),
                measures_from: "Compare groups".into(),
            });
            wb.explore_from_guide(format!("{project}/{table}"), facts);
        });
        res = res.child(
            super::button_row(
                small_button("Explore This Table", Kind::Plain, true, move || explore())
                    .test_id("compare-explore"),
                format!(
                    "Opens these {} in Explore a Table, with the groups and the test filled in, to try another test or figure. This step’s result stays as it is.",
                    words::n(groups(page).0, "sample", "samples")
                ),
            )
            .max_w(px(WIDE)),
        );
    }
    // The tables in Finder, as drawn: samples.csv, comparisons.csv and the
    // measures laid out for Prism.
    if let Some(file) = done
        .comparisons_table
        .clone()
        .or(done.samples_table.clone())
    {
        let reveal = a.cells.reveal(file);
        res = res.child(
            super::button_row(
                small_button("Show in Finder", Kind::Plain, true, move || reveal())
                    .test_id("compare-show-in-finder"),
                "samples.csv, comparisons.csv, and each measure laid out for Prism.",
            )
            .max_w(px(WIDE)),
        );
    }
    // The warnings first, as in every Guide (Juanjose, 2026-12-07), then
    // what passed.
    let mut notes = column().gap(px(look::GAP_6));
    let checks = step.map(|s| s.checks.as_slice()).unwrap_or_default();
    let passed = |c: &&GuidedCheck| c.outcome == GuidedOutcome::Pass;
    // R's own words under the pointer where a test can't be worked out.
    let facts = step.map(|s| &s.facts).unwrap_or(&serde_json::Value::Null);
    for check in checks.iter().filter(|c| !passed(c)) {
        notes = notes.child(with_r_words(check_line(check), r_words_of(facts, check)));
    }
    if let Some(floor) = floor_line(done, step, cells_found(page.analysis)) {
        notes = notes.child(mark_line(Mark::Ok, floor, true));
    }
    for check in checks.iter().filter(passed) {
        notes = notes.child(check_line(check));
    }
    notes = notes.child(look_at_note(if page.imaging.samples.batch_factor.is_some() {
        "Whether every sample moves the same way: a line joins each pair. One line going the other way would show here, not in the p-value."
    } else {
        "Whether one sample sits far from its group: each sample is a large dot, and a single one can move a small group’s mean."
    }))
    .children(history);
    split(page.wide, head, res, notes)
}

/// "For each measure, one-way ANOVA, then Dunnett’s test; Holm’s across
/// the measures": what ran, from the result's own rows.
fn test_words(page: &Page, done: &CompareFacts) -> String {
    let first = done
        .tests
        .first()
        .map(|t| t.label.clone())
        .unwrap_or_default();
    let of_first: Vec<&TestRow> = done.tests.iter().filter(|t| t.label == first).collect();
    let overall = of_first
        .iter()
        .find(|t| t.comparison.trim().is_empty())
        .map(|t| t.test.clone());
    let then = of_first
        .iter()
        .find(|t| !t.comparison.trim().is_empty())
        .map(|t| t.test.clone());
    let said = |name: &str| -> String {
        match name {
            "One-way ANOVA" => "one-way ANOVA".into(),
            "Blocked ANOVA" => "ANOVA with the experiment as a block".into(),
            "Mixed model" => "a mixed model with the sample as a grouping".into(),
            "Dunnett" => "Dunnett’s test".into(),
            "Tukey" => "Tukey’s test".into(),
            "Holm" => "each pair with Holm’s adjustment".into(),
            "Games-Howell" => "the Games–Howell test".into(),
            "Dunnett's T3" => "Dunnett’s T3".into(),
            "Kruskal-Wallis" => "Kruskal–Wallis".into(),
            "Friedman" => "Friedman’s test".into(),
            other => crate::quick::measure::words::typographic(other),
        }
    };
    let what = match (overall, then) {
        (Some(o), Some(t)) => format!("{}, then {}", said(&o), said(&t)),
        (Some(o), None) => said(&o),
        (None, Some(t)) => said(&t),
        (None, None) => "no test".into(),
    };
    let measures = done
        .tests
        .iter()
        .map(|t| t.label.as_str())
        .collect::<std::collections::BTreeSet<_>>()
        .len();
    let across = match page.g.cells.adjustment {
        ImageMeasureAdjustment::Holm if measures > 1 => "; Holm’s across the measures",
        _ => "",
    };
    format!("For each measure, {what}{across}")
}

/// The SuperPlots' Options… dialog over the window (Q1378): the
/// SuperPlot pressed on the left, what the engine's figure can change on
/// the right, for every SuperPlot. A choice draws nothing: Preview draws
/// them into the previews' folder, Keep compares the groups again with
/// them (the same numbers; Draw Again until Q1378, in a panel in the
/// step). Mounted once beside the window's other cards; only another
/// opening makes it again.
pub fn dialog(wb: &crate::workbench::Workbench) -> AnyElement {
    let wb = wb.clone();
    let options = wb.guide.image_options;
    let open = computed(move || options.with(|o| o.as_ref().map(|o| o.opened)));
    dynamic(move || {
        open.get()?;
        untracked(|| options.get().map(|o| dialog_card(&wb, &o)))
    })
    .into_element()
}

/// What the picture box says until there is a picture: a Preview drawing,
/// or the figure as kept being read.
fn waiting_for(drawing: bool) -> &'static str {
    if drawing {
        "Drawing…"
    } else {
        "Reading the figure…"
    }
}

/// The SuperPlot's widest and the choices' column.
const FIGURE: f32 = 520.0;
const COLUMN: f32 = 440.0;

fn dialog_card(wb: &crate::workbench::Workbench, open: &super::super::cells::ImageOptions) -> View {
    use crate::quick::view::options_dialog;
    let options = wb.guide.image_options;
    let status = dynamic(move || {
        let words = options.with(|o| o.as_ref().map(super::super::cells::ImageOptions::status))?;
        Some(options_dialog::status(words, "compare-figure-status"))
    });
    // The picture: Preview's, else the SuperPlot as kept.
    let fw = wb.clone();
    let step = GuidedStepId::CompareGroups;
    let figure = dynamic(move || {
        let open = options.get()?;
        let kept = fw
            .guide
            .figures
            .get(step, &open.file)
            .and_then(|t| match t {
                crate::guide::figures::Thumbnail::Ready(url, _) => Some(url),
                _ => None,
            });
        let mut col = view().w(px(FIGURE)).flex_none().gap(px(look::GAP_4)).child(
            crate::quick::guided::view::thumbnail_box(
                open.preview.or(kept),
                waiting_for(open.drawing),
            )
            .test_id("compare-figure-picture"),
        );
        if let Some(note) = open.note {
            col = col.child(line(note, gp().err).test_id("compare-figure-note"));
        }
        Some(col)
    });
    // The choices, made again as they change; the typed words keep their
    // boxes (they are the dialog's own signals).
    let draft = computed(move || options.with(|o| o.as_ref().map(|o| o.draft.clone())));
    let cw = wb.clone();
    let words = open.words.clone();
    let superplots = open.superplots;
    let column = dynamic(move || draft.get().map(|o| choices(&cw, &o)));
    let names = words_column(&words, superplots);
    let fs = wb.clone();
    let buttons = dynamic(move || {
        let open = options.get()?;
        let (preview, cancel, keep) = (fs.clone(), fs.clone(), fs.clone());
        Some(options_dialog::foot(
            None,
            Some(
                line(
                    "The numbers stay the same: Keep compares the groups again and draws every SuperPlot this way.",
                    gp().muted,
                )
                .number_of_lines(2)
                .into_element(),
            ),
            options_dialog::Button::new("Preview", !open.drawing, "compare-figure-preview", move || {
                preview.images_figure_preview()
            }),
            options_dialog::Button::new("Cancel", true, "compare-figure-cancel", move || {
                cancel.images_figure_options(None, Vec::new())
            }),
            // Keep waits while Preview draws: the device runs one image
            // job at a time.
            options_dialog::Button::new("Keep", !open.drawing, "compare-figure-keep", move || {
                keep.images_figure_use()
            }),
        ))
    });
    let cancel = wb.clone();
    options_dialog::dialog(options_dialog::Frame {
        id: "compare-figure".into(),
        head: options_dialog::head(
            "SuperPlot options".into(),
            Some(format!("{} by group", open.label)),
            status,
        )
        .into_element(),
        figure,
        column: column_of(column, names).into_element(),
        width: FIGURE + look::GAP_12 + COLUMN,
        below: None,
        foot: buttons,
        cancel: Rc::new(move || cancel.images_figure_options(None, Vec::new())),
    })
}

/// The choices above, the typed words under them.
fn column_of(choices: AnyElement, words: View) -> View {
    column()
        .w(px(COLUMN))
        .flex_none()
        .gap(px(look::GAP_8))
        .test_id("compare-figure-panel")
        .child(choices)
        .child(words)
}

/// The words typed (phase 5): the groups' names on every SuperPlot; with
/// one SuperPlot, its title and axis too. Made once, so the boxes keep the
/// keyboard.
fn words_column(w: &super::super::cells::FigureWords, superplots: usize) -> View {
    let p = gp();
    let label = |s: &str| line(s.to_string(), p.muted).w(px(110.0)).flex_none();
    let mut words = column().gap(px(look::GAP_6));
    let mut names = row().flex_wrap().child(label("Groups"));
    for (i, (g, s)) in w.names.iter().enumerate() {
        names = names.child(
            field(*s, g)
                .w(px(140.0))
                .test_id(&format!("compare-figure-name-{i}")),
        );
    }
    words = words.child(names);
    if superplots == 1 {
        words
            .child(
                row().child(label("Title")).child(
                    field(w.title, "")
                        .w(px(260.0))
                        .test_id("compare-figure-title"),
                ),
            )
            .child(
                row().child(label("Axis")).child(
                    field(w.axis, "")
                        .w(px(260.0))
                        .test_id("compare-figure-axis"),
                ),
            )
    } else {
        words.child(row().child(view().w(px(110.0)).flex_none()).child(line(
            "A title and an axis name each SuperPlot keeps its own: compare one measure to set them.",
            p.muted,
        )))
    }
}

/// What the engine's figure can change, for every SuperPlot.
fn choices(wb: &crate::workbench::Workbench, o: &sandhill_proto::GroupFigureOptions) -> View {
    use crate::quick::measure::view::track;
    let p = gp();
    let set = |change: fn(&mut sandhill_proto::GroupFigureOptions)| -> Act {
        let wb = wb.clone();
        Rc::new(move || wb.images_figure_draft(change))
    };
    let label = |s: &str| line(s.to_string(), p.muted).w(px(110.0)).flex_none();
    let choices = |name: &str, items: Vec<(&str, bool, Act)>| {
        let mut tr = track();
        for (text, on, act) in items {
            tr = tr.child(pill(text, on, move || act()));
        }
        row().child(label(name)).child(tr)
    };
    let names: Vec<String> = wb
        .guide
        .image_options
        .with_untracked(|o| {
            o.as_ref()
                .map(|o| o.words.names.iter().map(|(g, _)| g.clone()).collect())
        })
        .unwrap_or_default();
    // Okabe and Ito's colours: told apart by every kind of colour vision.
    const SAFE: [&str; 8] = [
        "#E69F00", "#56B4E9", "#009E73", "#F0E442", "#0072B2", "#D55E00", "#CC79A7", "#000000",
    ];
    let safe_on = !o.colours.is_empty();
    let to_safe: Act = {
        let wb = wb.clone();
        Rc::new(move || {
            let names = names.clone();
            wb.images_figure_draft(move |f| {
                f.colours = names
                    .iter()
                    .zip(SAFE.iter().cycle())
                    .map(|(g, c)| (g.clone(), c.to_string()))
                    .collect();
            })
        })
    };
    let only: Act = {
        let wb = wb.clone();
        Rc::new(move || wb.images_figure_draft(|f| f.significant_only = !f.significant_only))
    };
    column()
        .gap(px(look::GAP_6))
        .child(bold("Every SuperPlot".to_string()))
        .child(choices(
            "Bar",
            vec![
                ("95% interval", o.bar == "ci", set(|f| f.bar = "ci".into())),
                ("SD", o.bar == "sd", set(|f| f.bar = "sd".into())),
                ("SEM", o.bar == "sem", set(|f| f.bar = "sem".into())),
            ],
        ))
        .child(
            choices(
                "Marks",
                vec![
                    ("p", o.marks == "p", set(|f| f.marks = "p".into())),
                    (
                        "Stars",
                        o.marks == "stars",
                        set(|f| f.marks = "stars".into()),
                    ),
                    ("None", o.marks == "none", set(|f| f.marks = "none".into())),
                ],
            )
            .child(crate::welcome::widgets::checkbox(
                o.significant_only,
                "Only below 0.05",
                move |_| only(),
            )),
        )
        .child(choices(
            "Dots",
            vec![
                (
                    "Small",
                    o.dot_size == "small",
                    set(|f| f.dot_size = "small".into()),
                ),
                (
                    "Medium",
                    o.dot_size == "medium",
                    set(|f| f.dot_size = "medium".into()),
                ),
                (
                    "Large",
                    o.dot_size == "large",
                    set(|f| f.dot_size = "large".into()),
                ),
            ],
        ))
        .child(choices(
            "Text",
            vec![
                ("11 pt", o.text_size == 11.0, set(|f| f.text_size = 11.0)),
                ("13 pt", o.text_size == 13.0, set(|f| f.text_size = 13.0)),
                ("15 pt", o.text_size == 15.0, set(|f| f.text_size = 15.0)),
            ],
        ))
        .child(choices(
            "Colours",
            vec![
                ("The project’s", !safe_on, set(|f| f.colours.clear())),
                ("Colour-blind safe", safe_on, to_safe),
            ],
        ))
}

/// Whether a measure is a share of cells or of an area, shown in points.
fn is_share(id: &str) -> bool {
    id.strip_prefix("positive_")
        .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
        || id == "double_positive"
        || ["area_fraction_", "vessels_covered_", "ring_coverage_"]
            .iter()
            .any(|p| id.starts_with(p))
}

/// The comparisons as drawn: each measure's comparisons, the estimate and
/// its 95% interval, the test's p, and Holm's across the measures.
fn comparisons_table(page: &Page, done: &CompareFacts) -> Option<View> {
    use crate::quick::measure::words::{num, p_value};
    let rows: Vec<&TestRow> = done
        .tests
        .iter()
        .filter(|t| !t.comparison.trim().is_empty() && t.test != "Two-way ANOVA")
        .collect();
    if rows.is_empty() {
        return None;
    }
    let measures = rows
        .iter()
        .map(|t| t.label.as_str())
        .collect::<std::collections::BTreeSet<_>>()
        .len();
    let holm = page.g.cells.adjustment == ImageMeasureAdjustment::Holm && measures > 1;
    let ratios = page.g.cells.engine.compare_as == sandhill_proto::CompareAs::Ratios;
    let test = rows[0].test.clone();
    let p_head = if rows.iter().all(|r| r.test == test) {
        match test.as_str() {
            "Dunnett" => "p (Dunnett’s)".to_string(),
            "Tukey" => "p (Tukey’s)".to_string(),
            "Holm" => "p (Holm’s)".to_string(),
            "Games-Howell" => "p (Games–Howell)".to_string(),
            "Dunnett's T3" => "p (Dunnett’s T3)".to_string(),
            _ => "p".to_string(),
        }
    } else {
        "p".to_string()
    };
    let mut columns = vec![
        ("Measure".to_string(), 150.0),
        ("Comparison".into(), 120.0),
        (
            if ratios { "Ratio" } else { "Difference" }.to_string(),
            110.0,
        ),
        ("95% interval".into(), 120.0),
        (p_head, 110.0),
    ];
    if holm {
        columns.push((format!("p, {measures} measures (Holm’s)"), 170.0));
    }
    let mut lines = Vec::new();
    let mut last: Option<&str> = None;
    for r in rows {
        let scale = if is_share(&r.measure) && !ratios {
            100.0
        } else {
            1.0
        };
        let shown = if last == Some(r.label.as_str()) {
            String::new()
        } else {
            r.label.clone()
        };
        last = Some(r.label.as_str());
        let (a_, b_) = r
            .comparison
            .split_once(" - ")
            .map_or((r.comparison.clone(), String::new()), |(x, y)| {
                (x.to_string(), y.to_string())
            });
        let name = if b_.is_empty() {
            a_
        } else {
            format!("{a_} with {b_}")
        };
        let est = r.difference.map_or(String::new(), |d| {
            let v = d * scale;
            if ratios {
                format!("{} times", num(v))
            } else {
                let sign = if v > 0.0 { "+" } else { "" };
                let unit = match (scale == 100.0, num(v.abs()) == "1") {
                    (true, true) => " point",
                    (true, false) => " points",
                    _ => "",
                };
                format!("{sign}{}{unit}", num(v))
            }
        });
        let ci = match (r.ci_low, r.ci_high) {
            (Some(lo), Some(hi)) => format!("{} to {}", num(lo * scale), num(hi * scale)),
            _ => String::new(),
        };
        let mut cells = vec![
            shown,
            name,
            est,
            ci,
            r.p_value.map_or(String::new(), p_value),
        ];
        if holm {
            cells.push(r.p_holm.map_or(String::new(), p_value));
        }
        lines.push(cells);
    }
    Some(super::comparisons_table(
        "compare-comparisons",
        WIDE,
        &columns,
        &lines,
    ))
}

/// A test's sentence without the measure's name it starts with: the name
/// is already in bold before it.
pub fn sentence(test: &TestRow) -> String {
    let s = test.sentence.trim();
    // The caution the daemon appends is shown on its own line.
    let s = test
        .caution()
        .and_then(|w| s.strip_suffix(w))
        .map_or(s, str::trim_end);
    s.strip_prefix(&format!("{}:", test.label))
        .map(str::trim_start)
        .unwrap_or(s)
        .to_string()
}

/// A SuperPlot of a measure compared, by its file's ending
/// (`…-positive_1.png`): the record's figures also carry Positive cells'.
pub fn is_superplot(done: &CompareFacts, file: &str) -> bool {
    let stem = file.rsplit_once('.').map_or(file, |(s, _)| s);
    let measures = if done.selected_measures.is_empty() {
        done.tests
            .iter()
            .map(|t| t.measure.as_str())
            .collect::<Vec<_>>()
    } else {
        done.selected_measures.iter().map(String::as_str).collect()
    };
    measures
        .iter()
        .any(|m| !m.is_empty() && stem.ends_with(&format!("-{m}")))
}

fn finished(analysis: &sandhill_proto::GuidedAnalysis, id: GuidedStepId) -> bool {
    crate::quick::guided::step(analysis, id)
        .is_some_and(|s| crate::quick::guided::finished(s.status))
}

/// Cells were found and measured, not vessels only. Cells found before
/// Measure stopped counting them don't count: their steps are skipped.
fn cells_found(analysis: &sandhill_proto::GuidedAnalysis) -> bool {
    super::super::skipped(analysis, GuidedStepId::FindCells).is_none()
        && [
            GuidedStepId::FindCells,
            GuidedStepId::CheckCells,
            GuidedStepId::PositiveCells,
        ]
        .into_iter()
        .any(|id| finished(analysis, id))
}

/// How each sample's value is pooled from its fields, for what was
/// measured: cells, areas and vessels, or both.
fn pooling(analysis: &sandhill_proto::GuidedAnalysis) -> String {
    let mut parts = Vec::new();
    if cells_found(analysis) {
        parts.push(
            "Shares: all positive cells over all cells of the kept fields, so a nearly empty field weighs less. Brightness: the median over the sample’s cells.",
        );
    }
    if finished(analysis, GuidedStepId::PositiveAreas) {
        parts.push(if area_facts::measured(analysis).vessels {
            "Areas and vessel density: all positive pixels and vessels over all the tissue of the kept fields. Vessel sizes and coverage: the median over the sample’s vessels."
        } else {
            "Areas: all positive pixels over all the tissue of the kept fields."
        });
    }
    parts.join(" ")
}

/// "Every sample has at least 2 fields and 100 cells.", when no sample
/// was warned about for having fewer; without cells found (vessels
/// only), the fields alone.
pub fn floor_line(
    done: &CompareFacts,
    step: Option<&sandhill_proto::GuidedStep>,
    cells: bool,
) -> Option<String> {
    let c = done.comparison.as_ref()?;
    let warned = step.is_some_and(|s| s.checks.iter().any(|k| k.text.contains("has fewer than")));
    let fields = words::n(c.min_fields as usize, "field", "fields");
    (!warned).then(|| {
        if cells {
            format!(
                "Every sample has at least {fields} and {}.",
                words::n(c.min_cells as usize, "cell", "cells")
            )
        } else {
            format!("Every sample has at least {fields}.")
        }
    })
}

pub fn compare_footer(page: &Page, a: &Actions) -> View {
    if page.g.running(Work::Compare)
        && let Some(f) = running_footer(
            page,
            a,
            "Comparing the groups".into(),
            "comparing the groups",
        )
    {
        return f;
    }
    let c = &page.g.cells;
    if c.compare_change && c.draft.is_some() {
        return choose_footer(page, a);
    }
    let busy = page.sending() || page.g.running.is_some();
    let go = a.cells.act(|wb| {
        wb.images_compare_change(false);
        wb.images_compare();
    });
    let change = {
        let open = a.cells.act(|wb| wb.images_compare_change(true));
        small_button(
            "Change…",
            Kind::Plain,
            !busy && !c.compare_change,
            move || open(),
        )
        .test_id("compare-change-open")
    };
    if let Some(first) = waiting(page) {
        return bar(
            Mark::Warn,
            first.split(":").next().unwrap_or(first).to_string() + ".",
            vec![
                small_button("Compare Groups", Kind::Primary, false, || {}).test_id("compare-run"),
            ],
        );
    }
    let ticked = c.measures.as_ref().map_or(0, Vec::len);
    if let Some((Work::Compare, log)) = &page.g.failed {
        let log_ = a.show_log.clone();
        let missing = log
            .lines()
            .find_map(|l| l.split_once("Missing R packages:"))
            .map(|(_, rest)| format!("Missing R packages: {}", rest.trim()));
        return bar(
            Mark::No,
            missing.unwrap_or_else(|| "Comparing stopped.".into()),
            vec![
                small_button("Show Log", Kind::Plain, true, move || log_())
                    .test_id("images-show-log"),
                small_button(
                    "Compare Groups",
                    Kind::Primary,
                    !busy && ticked > 0,
                    move || go(),
                )
                .test_id("compare-run"),
            ],
        );
    }
    let done = facts::compare(page.analysis);
    if !done.tests.is_empty() && !c.compare_change {
        let open = a.open.clone();
        return bar(
            Mark::Ok,
            "Ready to write the report".into(),
            vec![
                change,
                small_button("Run Again", Kind::Plain, !busy && ticked > 0, move || go())
                    .test_id("compare-again"),
                small_button("Continue", Kind::Primary, !busy, move || {
                    open(GuidedStepId::Report)
                })
                .test_id("guided-continue"),
            ],
        );
    }
    let (samples, _) = groups(page);
    plain_bar(
        format!(
            "Compares {} in {}.",
            words::n(ticked, "measure", "measures"),
            words::n(samples, "sample", "samples")
        ),
        vec![
            change,
            small_button(
                "Compare Groups",
                Kind::Primary,
                !busy && ticked > 0,
                move || go(),
            )
            .test_id("compare-run"),
        ],
    )
}

/// The rail's line for Compare groups: its first result's sentence.
pub fn compare_rail(page: &Page) -> Option<String> {
    let done = facts::compare(page.analysis);
    let first = done.tests.first()?;
    Some(match first.p_holm.or(first.p_value) {
        Some(p) if p < 0.05 => format!("{}: a difference", first.label),
        Some(_) => format!("{}: no clear difference", first.label),
        None => first.label.clone(),
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::super::super::facts::{RegionPair, region_choice, region_options};
    use super::*;

    fn groups(rows: &[(&str, &str, &[&str])]) -> BTreeMap<String, BTreeMap<String, Vec<String>>> {
        let mut out: BTreeMap<String, BTreeMap<String, Vec<String>>> = BTreeMap::new();
        for (region, group, samples) in rows {
            out.entry(region.to_string()).or_default().insert(
                group.to_string(),
                samples.iter().map(|s| s.to_string()).collect(),
            );
        }
        out
    }

    #[test]
    fn regions_pair_within_samples_and_groups_only_where_all_have_them() {
        // Only tumour samples have Tumour and Stroma: one pair, no
        // within-region comparison, Normal stays on the whole tissue.
        let by = groups(&[
            ("Tumour", "Tumour", &["P01_T", "P02_T", "P03_T"]),
            ("Stroma", "Tumour", &["P01_T", "P02_T", "P03_T"]),
        ]);
        // Two fields each with both regions: the names repeat per field.
        let order = ["Tumour", "Stroma", "Tumour", "Stroma"].map(String::from);
        let names = ["Normal".to_string(), "Tumour".to_string()];
        let o = region_options(&order, &names, &by);
        assert_eq!(
            o.pairs,
            vec![RegionPair {
                a: "Tumour".into(),
                b: "Stroma".into(),
                samples: 3
            }]
        );
        assert!(o.within.is_empty());
        assert_eq!(o.without, vec!["Normal".to_string()]);
        // Every pair is ticked until one is chosen.
        let (pairs, _) = region_choice(&o, None, &[]);
        assert_eq!(pairs, vec![["Tumour".to_string(), "Stroma".to_string()]]);
        let (pairs, _) = region_choice(&o, Some(&[]), &[]);
        assert!(pairs.is_empty());

        // Stroma in both groups: offered inside Stroma, unticked at first.
        let by = groups(&[
            ("Stroma", "Tumour", &["P01_T"]),
            ("Stroma", "Normal", &["P01_N"]),
        ]);
        let o = region_options(&["Stroma".to_string()], &names, &by);
        assert!(o.pairs.is_empty());
        assert_eq!(o.within, vec!["Stroma".to_string()]);
        let (_, within) = region_choice(&o, None, &[]);
        assert!(within.is_empty());
        let (_, within) = region_choice(&o, None, &["Stroma".to_string(), "Gone".to_string()]);
        assert_eq!(within, vec!["Stroma".to_string()]);
    }

    #[test]
    fn the_gain_caution_reads_short() {
        assert_eq!(
            caution_short(
                "CD31’s detector gain followed the groups. A shared threshold can give different results because of acquisition."
            ),
            "CD31’s detector gain followed the groups"
        );
        let row = TestRow {
            label: "CD31+ area".into(),
            sentence: "CD31+ area: 7.0% against 3.9%. CD31’s detector gain followed the groups. A shared threshold can give different results because of acquisition.".into(),
            acquisition_warning: Some("CD31’s detector gain followed the groups. A shared threshold can give different results because of acquisition.".into()),
            ..TestRow::default()
        };
        assert_eq!(sentence(&row), "7.0% against 3.9%.");
    }
}
