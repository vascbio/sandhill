//! Compare groups (drawn as `g-before`, `g-done`, `g-change`, `g-welch`,
//! `g-anova`, `g-rmissing`; questions 515 and 516): each sample gives one
//! value per measure, and the test compares those values. Welch's t-test
//! for two unpaired groups, the paired t-test for pairs, and for three or
//! more a one-way ANOVA (a blocked one when the groups are matched), then
//! Dunnett's test of each group against the first in the samples' order.
//! The words say what `compare.R` runs today (question 1078): the rank
//! tests only for two groups, and the figure's one bracket carries the
//! overall test's p. Brightness measures whose settings followed the groups are
//! unticked, with Test Anyway… asked in their row. Every result carries
//! its bleed-through warning (question 510).

use nsh_core::prelude::*;
use sandhill_proto::{
    GuidedCheck, GuidedOutcome, GuidedStepId, ImageGroupTest, ImageMeasureAdjustment,
};

use super::super::facts::{self, CompareFacts, ComparisonPlan, MeasureOption, TestRow};
use super::super::{Work, run, words};
use super::{
    Actions, Mark, Page, WIDE, bar, makes, mark_line, muted, plain_bar, running_footer, split,
};
use crate::look;
use crate::quick::guided::reads::view::{tick, title, top};
use crate::quick::guided::view::{
    bold, check_line, column, look_at_note, plot_grid, prose, result_table, row, t,
};
use crate::quick::view::{field, gp, line, pill, small_button};
use crate::welcome::widgets::Kind;

const PROSE: &str = "Each sample gives one value per measure: its fields are pooled first, so people count as people, not as cells. The test compares those values.";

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
    let areas =
        super::super::area_facts::area_markers(page.analysis).is_some_and(|m| !m.is_empty());
    (areas && !done(GuidedStepId::PositiveAreas))
        .then_some("Save the lines in Positive areas first: the areas and vessels come from them.")
}

/// The regions' choices, from the plan (question 541).
fn region_options(page: &Page, plan: &ComparisonPlan) -> facts::RegionOptions {
    let order: Vec<String> = super::super::area_facts::regions(page.analysis)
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

/// The samples kept, and the groups they make.
fn groups(page: &Page) -> (usize, Vec<String>) {
    let s = &page.imaging.samples;
    let kept: Vec<_> = s.rows.iter().filter(|r| r.keep).collect();
    let mut names: Vec<String> = s
        .group_factor
        .as_ref()
        .map(|g| {
            kept.iter()
                .filter_map(|r| r.factors.get(g).cloned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names.dedup();
    (kept.len(), names)
}

/// The group Dunnett's test compares the others with: `compare.R` takes
/// the group of the first sample it is given, in the samples' order (the
/// app names no other).
fn control_group(page: &Page) -> Option<String> {
    let s = &page.imaging.samples;
    let g = s.group_factor.as_ref()?;
    s.rows
        .iter()
        .filter(|r| r.keep && r.usable_fields > 0)
        .find_map(|r| r.factors.get(g).cloned())
}

/// "Dunnett’s test of each group against Vehicle".
fn dunnett_words(page: &Page) -> String {
    if page.g.cells.every_pair {
        return "Tukey’s test of every pair".to_string();
    }
    match control_group(page) {
        Some(g) => format!("Dunnett’s test of each group against {g}, the first in Your samples"),
        None => "Dunnett’s test of each group against the first in Your samples".to_string(),
    }
}

/// "each group against Vehicle", or "every pair".
fn against_words(page: &Page) -> String {
    if page.g.cells.every_pair {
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
    let how = match (test, names.len(), paired.as_deref()) {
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

pub fn compare_body(page: &Page, a: &Actions) -> View {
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
        return body.child(prose(PROSE)).child(muted(first));
    }
    if page.g.running(Work::Compare) {
        let progress = page
            .g
            .running
            .as_ref()
            .and_then(|r| run::progress_line(&r.job.output))
            .unwrap_or_else(|| "Starting R…".into());
        return body
            .child(prose(PROSE))
            .child(mark_line(Mark::Busy, progress, false))
            .child(muted(
                "You can go on meanwhile: Sandhill tells you when the groups are compared.",
            ));
    }
    if let Some((Work::Compare, log)) = &page.g.failed {
        body = body.child(failure(page, a, log));
    }
    let done = facts::compare(page.analysis);
    let step = facts::step_of(page.analysis, GuidedStepId::CompareGroups);
    if !done.tests.is_empty() && !c.compare_change {
        return results(page, a, &done, step, body);
    }
    body = body.child(prose(PROSE)).child(
        t(test_sentence(page, c.test))
            .max_w(px(WIDE))
            .test_id("compare-sentence"),
    );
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
    if c.compare_change {
        body = body.child(change(page, a));
    }
    match &c.plan {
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
    }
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
    for (section, of_areas) in [("Cells", false), ("Areas and vessels", true)] {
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

/// Change…: the test.
fn change(page: &Page, a: &Actions) -> View {
    let p = gp();
    let c = &page.g.cells;
    let (_, names) = groups(page);
    let paired = page.imaging.samples.batch_factor.is_some();
    let auto = match (names.len(), paired) {
        (2, true) => "Paired t-test",
        (2, false) => "Welch’s t-test",
        (_, true) => "Blocked ANOVA, then Dunnett’s",
        _ => "One-way ANOVA, then Dunnett’s",
    };
    // The engine (phase 2, Q1078): a rank test for any number of groups,
    // and every pair as Tukey's.
    let two = names.len() < 3;
    let control = control_group(page).unwrap_or_else(|| "the first group".into());
    let every = |on: bool| {
        a.cells
            .act(move |wb| wb.guide.images.update(|g| g.cells.every_pair = on))
    };
    let (each_with, every_pair) = (every(false), every(true));
    let pick = |t: ImageGroupTest| {
        a.cells
            .act(move |wb| wb.guide.images.update(|g| g.cells.test = t))
    };
    let (pa, pr, pm) = (
        pick(ImageGroupTest::Automatic),
        pick(ImageGroupTest::RankSum),
        pick(ImageGroupTest::MixedModel),
    );
    let close = a.cells.act(|wb| wb.images_compare_change(false));
    let adjust = |to: ImageMeasureAdjustment| {
        a.cells
            .act(move |wb| wb.guide.images.update(|g| g.cells.adjustment = to))
    };
    let (holm, none) = (
        adjust(ImageMeasureAdjustment::Holm),
        adjust(ImageMeasureAdjustment::None),
    );
    // Without cells (vessels only) a sample needs fields alone.
    let with_cells = cells_found(page.analysis);
    let floors = c.floors.map(|(fields, cells)| {
        let submit = a.cells.act(|wb| wb.images_compare_floors());
        let submit2 = submit.clone();
        let mut floor = row()
            .child(t("A sample needs").w(px(160.0)).flex_none())
            .child(
                field(fields, "")
                    .label("Fields a sample needs")
                    .w(px(56.0))
                    .on_submit(move |_: &str| submit())
                    .test_id("compare-min-fields"),
            );
        if with_cells {
            floor = floor
                .child(t("fields and"))
                .child(
                    field(cells, "")
                        .label("Cells a sample needs")
                        .w(px(64.0))
                        .on_submit(move |_: &str| submit2())
                        .test_id("compare-min-cells"),
                )
                .child(t("cells"));
        } else {
            floor = floor.child(t("fields"));
        }
        floor.child(line("Fewer: a warning, never a silent drop.", p.muted))
    });
    column()
        .gap(px(look::GAP_6))
        .p(px(look::GAP_8))
        .rounded(px(look::RADIUS))
        .border(px(look::HAIRLINE))
        .border_color(p.line)
        .max_w(px(770.0))
        .test_id("compare-change")
        .child(
            row()
                .child(t("Test").w(px(160.0)).flex_none())
                .child(pill(auto, c.test == ImageGroupTest::Automatic, move || pa()))
                .child(pill(
                    if two { "Rank test" } else { "Rank test (Kruskal–Wallis)" },
                    c.test == ImageGroupTest::RankSum,
                    move || pr(),
                ))
                .child(pill(
                    "Every field, sample as a group",
                    c.test == ImageGroupTest::MixedModel,
                    move || pm(),
                )),
        )
        .child(
            row().child(view().w(px(160.0)).flex_none()).child(
                line(
                    if two {
                        "Rank test: Wilcoxon’s for pairs, Mann–Whitney for two unpaired groups; with few samples it can’t reach small p-values. Every field: a mixed model with the sample as a group, worked out with nlme from the Statistics kit."
                    } else {
                        "Rank test: Kruskal–Wallis then Dunn’s test (Friedman’s for pairs), each with Holm’s; with few samples it can’t reach small p-values. Every field: a mixed model with the sample as a group, worked out with nlme from the Statistics kit."
                    },
                    p.muted,
                )
                .max_w(px(540.0)),
            ),
        )
        .children((!two).then(|| {
            row()
                .child(t("Compare").w(px(160.0)).flex_none())
                .child(pill(
                    &format!("Each group with {control}"),
                    !c.every_pair,
                    move || each_with(),
                ))
                .child(pill("Every pair (Tukey’s)", c.every_pair, move || every_pair()))
        }))
        .child(
            row()
                .child(t("Adjust across measures").w(px(160.0)).flex_none())
                .child(pill(
                    "Holm",
                    c.adjustment == ImageMeasureAdjustment::Holm,
                    move || holm(),
                ))
                .child(pill(
                    "None",
                    c.adjustment == ImageMeasureAdjustment::None,
                    move || none(),
                )),
        )
        .children(floors)
        .child(
            row()
                .child(t("Pool the fields").w(px(160.0)).flex_none())
                .child(line(pooling(page.analysis), p.muted).max_w(px(540.0))),
        )
        .child(
            row()
                .child(view().w(px(160.0)).flex_none())
                .child(small_button("Done", Kind::Primary, true, move || close()).test_id("compare-change-done")),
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
            column()
                .gap(px(look::GAP_6))
                .test_id("compare-missing")
                .child(top("Comparing stopped.".into(), None))
                .child(line(format!("Missing R packages: {list}."), p.err))
                .child(t(format!(
                    "Install them in R and Python for {}, then compare again. Nothing already saved was changed.",
                    page.device
                )))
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
) -> View {
    let mut res = column().gap(px(look::GAP_8));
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
    if let Some(step) = step {
        a.cells.sync_figures(step);
        let plots: Vec<_> = step
            .figures
            .iter()
            .filter(|f| is_superplot(done, &f.file))
            .map(|f| a.cells.figure(GuidedStepId::CompareGroups, f))
            .collect();
        if !plots.is_empty() {
            // The engine draws a bracket for each comparison (Q1078).
            res = res.child(plot_grid(plots));
        }
    }
    // Explore This Table (Q1150): the samples in a new Explore session,
    // the design filled in from this Guide; this step's result stays.
    if let Some(table) = done.explore_table.clone() {
        let paired = page.imaging.samples.batch_factor.is_some();
        let control = control_group(page);
        let colours = done.explore_colours.clone();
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
            facts.options.colours = colours.clone();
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
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_8))
                .max_w(px(WIDE))
                .child(small_button("Explore This Table", Kind::Plain, true, move || explore()).test_id("compare-explore"))
                .child(muted(format!(
                    "Opens these {} in Explore a Table, with the groups and the test filled in, to try another test or figure. This step’s result stays as it is.",
                    words::n(groups(page).0, "sample", "samples")
                ))),
        );
    }
    for (label, file) in [
        ("Per sample", &done.samples_table),
        ("Comparisons", &done.comparisons_table),
    ] {
        if let Some(file) = file {
            let open = a.cells.open_file(file.clone());
            res = res.child(result_table(
                label,
                small_button("Open Table", Kind::Plain, true, move || open()).test_id(&format!(
                    "compare-open-{}",
                    label.to_lowercase().replace(' ', "-")
                )),
            ));
        }
    }
    // The warnings first, as in every Guide (Juanjose, 2026-12-07), then
    // what passed.
    let mut notes = column().gap(px(look::GAP_6));
    let checks = step.map(|s| s.checks.as_slice()).unwrap_or_default();
    let passed = |c: &&GuidedCheck| c.outcome == GuidedOutcome::Pass;
    for check in checks.iter().filter(|c| !passed(c)) {
        notes = notes.child(check_line(check));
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
    }));
    split(page.wide, head, res, notes)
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
        parts.push(
            "Areas and vessel density: all positive pixels and vessels over all the tissue of the kept fields. Vessel sizes and coverage: the median over the sample’s vessels.",
        );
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
