//! A Western blot's answer: the pages of Normalise and Compare groups
//! (drawn in `docs/design/ui/western-qpcr/` as `normalise` and
//! `western-figure`), made from plain values so they draw without a
//! window. Every number the device or R worked out comes from the record.

use nsh_core::prelude::*;
use sandhill_proto::{
    BlotDivide, BlotFigureOptions, BlotLaneHolds, BlotNormalised, BlotShow, GuidedCheck,
    GuidedOutcome, GuidedStep, ImageComparison, ImageGroupTest, NPG_GROUPS,
};

use super::pages::{Page, button, check_lines, notes_head, warnings};
use super::thousands;
use crate::look;
use crate::quick::guided::finished;
use crate::quick::guided::images::view::{
    Act, Do, Mark, bar, button_row, card, cell, cell_text, dropdown, muted, split,
};
use crate::quick::guided::qpcr::answer_pages::{fold, fold_rows, p_value};
use crate::quick::guided::reads::view::{
    numeric_column_width, scrolling_table, table_box, table_row, tick, title,
};
use crate::quick::guided::view::{
    bold, column, look_at_note, plot_grid, prose, row, t, thumbnail_box,
};
use std::rc::Rc;

use crate::quick::view::{gp, line, options_dialog, pill};
use crate::welcome::widgets::Kind;

pub const NORMALISE_EXPLAINED: &str = "No two lanes hold exactly the same amount of protein. Each band is divided by its own lane’s loading control, so that what is left is the protein and not the loading.";
pub const WHY_TOTAL: &str = "It adds up everything in the lane, so one protein changing with the treatment can’t tilt it, and it stays in range where a strong housekeeping band runs out. Several journals now prefer it. A housekeeping protein stays a choice.";
pub const WHY_PROTEIN: &str = "There is no total-protein picture, so one protein stands for how much went into each lane. It must not change with the treatment, and its band must stay in range: the checks above say whether it did.";
/// Normalise's What to look at, for the figures drawn: the loading
/// figures only with a loading control measured, and the linear range's
/// (the third figure, phase 5) with a dilution series. A series alone was
/// told about a left figure that wasn't there (phase 5's real run).
pub fn normalise_look(n: &sandhill_proto::BlotNormalise) -> String {
    let loading = n
        .lanes
        .iter()
        .any(|l| l.total.is_some() || l.housekeeping.is_some());
    let linear = !n.linear.is_empty();
    match (loading, linear) {
        (true, false) => NORMALISE_LOOK.to_string(),
        (true, true) => format!("{NORMALISE_LOOK} {LINEAR_LOOK}"),
        (false, true) => {
            let mut first = LINEAR_LOOK.to_string();
            first.replace_range(..1, "i");
            first
        }
        (false, false) => "each band as measured: the numbers keep any difference in how much went into each lane.".to_string(),
    }
}

/// The linear range's figure: the steps of the series the antibody
/// follows are filled.
const LINEAR_LOOK: &str = "In the figure against the amount loaded, each antibody’s filled dots are the loads it follows: the samples’ load (dashed) should fall among them.";

pub const NORMALISE_LOOK: &str = "the left figure should be flat, and no group should sit above the others. In the right figure the dots should follow the dashed line: dots that flatten out are bands the camera or the antibody couldn’t follow.";
pub const COMPARE_EXPLAINED: &str = "One value for each sample, compared between the groups. A sample is one experiment, not one lane: lanes of the same sample are averaged first.";
pub const NEVER_DOES: &str = "Brighten one lane alone, hide a band, or join lanes from different gels without a line between them. A changed brightness is the same for the whole strip and is written in the methods.";
pub const COMPARE_LOOK: &str = "the dots before the p-value: three experiments that agree are worth more than a small p. On this scale each step up is a doubling, so a band twice as strong and one half as strong sit as far from 1.";
pub const FIGURE_SAVE: &str =
    "TIFF, PNG or PDF at the pictures’ own resolution, with the labels and sizes.";
pub const UNCROPPED: &str = "Each whole picture with its lanes, sizes and the cuts marked: what journals ask for beside a figure.";

/// A tick with its words beside it.
fn ticked(label: &str, on: bool, act: Act) -> View {
    row()
        .gap(px(look::GAP_4))
        .items_center()
        .child(tick(Some(on), true, label, move |_| act()))
        .child(t(label.to_string()))
}

/// A group's colour: the project's NPG order, as the figures draw it.
fn group_dot(levels: &[String], group: &str) -> View {
    let at = levels.iter().position(|g| g == group).unwrap_or(0);
    let code = sandhill_proto::parse_colour(NPG_GROUPS[at % NPG_GROUPS.len()])
        .map_or(0x888888, |c| c.as_u32());
    look::dot(look::both(code, code))
}

/// "1,000": the power of ten that shows a protein's smallest ratio as 1
/// or more, as the drawing's "PSA ÷ total protein × 1,000".
pub fn scale_for(ratios: &[f64]) -> u64 {
    let smallest = ratios
        .iter()
        .copied()
        .filter(|x| *x > 0.0)
        .fold(f64::INFINITY, f64::min);
    if !smallest.is_finite() {
        return 1;
    }
    let mut scale = 1u64;
    while smallest * (scale as f64) < 1.0 && scale < 1_000_000_000 {
        scale *= 10;
    }
    scale
}

/// A ratio as the table prints it: 4.8, 35.9, 0.52.
pub fn ratio(x: f64) -> String {
    if x >= 1.0 {
        format!("{x:.1}")
    } else {
        format!("{x:.2}")
    }
}

// ---- Normalise --------------------------------------------------------------

pub fn normalise_body(page: &Page, d: &Do, step: &GuidedStep, figures: Option<View>) -> View {
    let p = gp();
    let head = column()
        .gap(px(look::GAP_8))
        .child(title("Normalise"))
        .child(prose(NORMALISE_EXPLAINED));
    let mut results = column().gap(px(look::GAP_8));
    if let Some(error) = &page.g.error {
        results = results.child(line(error.clone(), p.err).max_w(px(760.0)));
    }
    let Some(n) = page.blots.normalise.as_ref() else {
        results = results.child(muted(
            "Working out each band against its lane’s loading control…",
        ));
        return split(page.wide, head, results, column());
    };
    let reference = n
        .reference
        .clone()
        .unwrap_or_else(|| "the reference".into());
    // Divide each band by its lane's …
    let mut divide = row()
        .gap(px(look::GAP_6))
        .items_center()
        .test_id("blots-divide")
        .child(t("Divide each band by its lane’s"));
    let mut choices: Vec<BlotDivide> = n.offered.clone();
    choices.push(BlotDivide::Nothing);
    for choice in choices {
        let label = match &choice {
            BlotDivide::Total => "Total protein".to_string(),
            BlotDivide::Protein(p) => p.clone(),
            BlotDivide::Nothing => "Nothing".to_string(),
        };
        let on = n.divide == choice;
        let act = d.act(move |wb| wb.blots_normalise(Some(choice.clone()), None, None, false));
        divide = divide.child(pill(&label, on, move || act()));
    }
    divide = divide.child(muted(n.why.clone()));
    results = results.child(divide);
    // Show each protein as …
    let mut show = row()
        .gap(px(look::GAP_6))
        .items_center()
        .test_id("blots-show")
        .child(t("Show each protein as"));
    for (label, which) in [
        (format!("Fold of {reference}"), BlotShow::FoldOfReference),
        ("As measured".to_string(), BlotShow::AsMeasured),
    ] {
        let act = d.act(move |wb| wb.blots_normalise(None, Some(which), None, false));
        show = show.child(pill(&label, n.show == which, move || act()));
    }
    show = show.child(muted(match n.show {
        BlotShow::FoldOfReference => {
            format!("{reference}’s samples average 1; each keeps its own value.")
        }
        BlotShow::AsMeasured => "Each band ÷ its loading control, as it is.".to_string(),
    }));
    results = results.child(show);
    if page.g.normalise_change {
        results = results.child(normalise_change(page, d, &reference));
    }
    if let Some(figures) = figures {
        results = results.child(figures);
    }
    // The table, one protein at a time.
    let protein = page
        .g
        .table_protein
        .clone()
        .filter(|p| n.proteins.contains(p))
        .or_else(|| n.proteins.first().cloned())
        .unwrap_or_default();
    if n.proteins.len() > 1 {
        let mut pills = row()
            .gap(px(look::GAP_6))
            .items_center()
            .test_id("blots-table-protein")
            .child(t("Table of"));
        for name in &n.proteins {
            let pick = name.clone();
            let act = d.act(move |wb| {
                let pick = pick.clone();
                wb.blots_update(move |g| g.table_protein = Some(pick))
            });
            pills = pills.child(pill(name, *name == protein, move || act()));
        }
        results = results.child(pills);
    }
    let rows: Vec<_> = n.rows.iter().filter(|r| r.protein == protein).collect();
    let control = match &n.divide {
        BlotDivide::Total => "Total protein".to_string(),
        BlotDivide::Protein(p) => p.clone(),
        BlotDivide::Nothing => String::new(),
    };
    let divided_by = rows
        .first()
        .map(|r| r.divided_by.clone())
        .unwrap_or_default();
    let own_total = divided_by != n.divide.label() && !divided_by.is_empty();
    let scale = scale_for(&rows.iter().filter_map(|r| r.ratio).collect::<Vec<_>>());
    let levels = crate::quick::guided::blots::answer::groups_of(page.blots, n.reference.as_deref());
    let several = n.several;
    let ratio_head = if n.divide == BlotDivide::Nothing && !own_total {
        format!("{protein}, in thousands")
    } else {
        let by = if own_total {
            divided_by.clone()
        } else {
            n.divide.label()
        };
        if scale > 1 {
            format!("{protein} ÷ {by} × {}", thousands(scale as i64))
        } else {
            format!("{protein} ÷ {by}")
        }
    };
    let loaded = (n.divide != BlotDivide::Nothing || own_total).then_some(if own_total {
        &divided_by
    } else {
        &control
    });
    let folds = (n.show == BlotShow::FoldOfReference).then(|| format!("Fold of {reference}"));
    let volume = |r: &BlotNormalised| super::in_thousands(r.volume);
    let loading = |r: &BlotNormalised| r.loading.map_or_else(|| "–".into(), super::in_thousands);
    let ratio_words = |r: &BlotNormalised| {
        r.ratio.map_or_else(
            || "–".into(),
            |x| {
                if n.divide == BlotDivide::Nothing && !own_total {
                    super::in_thousands(x)
                } else {
                    ratio(x * scale as f64)
                }
            },
        )
    };
    let fold_words = |r: &BlotNormalised| r.fold.map_or_else(|| "–".into(), |f| format!("{f:.2}"));
    // Each column holds its heading and every name in it whole (Juanjose,
    // 2026-12-23), and is never narrower than drawn; a table wider than its
    // room scrolls.
    let fits = |drawn: f32, heading: &str, words: Vec<String>| {
        numeric_column_width(heading, words.iter().map(String::as_str)).max(drawn)
    };
    let each = |words: &dyn Fn(&BlotNormalised) -> String| rows.iter().map(|r| words(r)).collect();
    let membrane_w = if several { 70.0 } else { 0.0 };
    let lane_w = 44.0;
    let sample_w = fits(96.0, "Sample", each(&|r| r.sample.clone()));
    // The dot and its gap come before a group's name.
    let group_w = fits(96.0, "Group", each(&|r| r.group.clone())) + look::BUSY_DOT + look::GAP_4;
    let volume_w = fits(70.0, &protein, each(&volume));
    let loading_w = loaded.map_or(0.0, |control| fits(96.0, control, each(&loading)));
    let ratio_w = fits(120.0, &ratio_head, each(&ratio_words));
    let fold_w = folds
        .as_ref()
        .map_or(0.0, |folds| fits(96.0, folds, each(&fold_words)));
    let mut header = table_row(true, false).test_id("blots-normalised-headings");
    if several {
        header = header.child(cell(Some(membrane_w), bold("Membrane")));
    }
    header = header
        .child(cell(Some(lane_w), bold("Lane").text_right()))
        .child(cell(Some(sample_w), bold("Sample")))
        .child(cell(Some(group_w), bold("Group")))
        .child(cell(Some(volume_w), bold(protein.clone()).text_right()));
    if let Some(control) = loaded {
        header = header.child(cell(Some(loading_w), bold(control.clone()).text_right()));
    }
    header = header.child(cell(None, bold(ratio_head.clone()).text_right()).min_w(px(ratio_w)));
    if let Some(folds) = &folds {
        header = header.child(cell(Some(fold_w), bold(folds.clone()).text_right()));
    }
    let mut table = table_box().w_full().max_w(px(1100.0)).child(header);
    for (i, r) in rows.iter().enumerate() {
        let mut line_row = table_row(false, i % 2 == 1).test_id(&format!("blots-normalised-{i}"));
        if several {
            line_row = line_row.child(cell(Some(membrane_w), cell_text(r.membrane.to_string())));
        }
        line_row = line_row
            .child(cell(
                Some(lane_w),
                cell_text((r.lane + 1).to_string()).text_right(),
            ))
            .child(cell(Some(sample_w), cell_text(r.sample.clone())))
            .child(cell(
                Some(group_w),
                view()
                    .flex_row()
                    .gap(px(look::GAP_4))
                    .items_center()
                    .child(group_dot(&levels, &r.group).flex_shrink_0())
                    .child(cell_text(r.group.clone())),
            ))
            .child(cell(Some(volume_w), cell_text(volume(r)).text_right()));
        if loaded.is_some() {
            line_row = line_row.child(cell(Some(loading_w), cell_text(loading(r)).text_right()));
        }
        line_row =
            line_row.child(cell(None, cell_text(ratio_words(r)).text_right()).min_w(px(ratio_w)));
        if folds.is_some() {
            line_row = line_row.child(cell(Some(fold_w), cell_text(fold_words(r)).text_right()));
        }
        table = table.child(line_row);
    }
    let columns =
        membrane_w + lane_w + sample_w + group_w + volume_w + loading_w + ratio_w + fold_w;
    results = results.child(scrolling_table(table, columns));
    // The notes: the checks, why this control, what to look at.
    let mut notes = check_lines(
        column().gap(px(look::GAP_6)).child(notes_head(&n.checks)),
        &n.checks,
    );
    match &n.divide {
        BlotDivide::Total => {
            notes = notes.child(card("Why total protein", 460.0).child(muted(WHY_TOTAL)));
        }
        BlotDivide::Protein(p) => {
            notes = notes.child(card(&format!("Why {p}"), 460.0).child(muted(WHY_PROTEIN)));
        }
        BlotDivide::Nothing => {}
    }
    let _ = step;
    notes = notes.child(look_at_note(normalise_look(n)));
    split(page.wide, head, results, notes)
}

/// Normalise's Change…: the group the folds are of.
fn normalise_change(page: &Page, d: &Do, reference: &str) -> View {
    let levels = crate::quick::guided::blots::answer::groups_of(page.blots, Some(reference));
    let items = levels
        .iter()
        .map(|g| {
            let pick = g.clone();
            (
                g.clone(),
                g == reference,
                d.act(move |wb| {
                    wb.blots_normalise_change(false);
                    wb.blots_normalise(None, None, Some(pick.clone()), false);
                }),
            )
        })
        .collect();
    let cancel = d.act(|wb| wb.blots_normalise_change(false));
    look::on_escape({
        let cancel = cancel.clone();
        move || cancel()
    });
    card("Change the reference group", 520.0)
        .test_id("blots-normalise-change")
        .child(
            row()
                .gap(px(look::GAP_8))
                .items_center()
                .child(t("Folds of").w(px(90.0)))
                .child(dropdown(
                    reference,
                    300.0,
                    "blots-normalise-reference",
                    items,
                )),
        )
        .child(muted("Compare groups compares with this group too."))
        .child(row().child(view().flex_1()).child(button(
            "Cancel",
            Kind::Plain,
            true,
            "blots-normalise-cancel",
            cancel,
        )))
}

/// `draw`: the way to its figures while none are there, though they could be
/// drawn.
pub fn normalise_footer(page: &Page, d: &Do, step: &GuidedStep, draw: Option<View>) -> View {
    let Some(n) = page.blots.normalise.as_ref() else {
        return bar(Mark::Note, "Working out Normalise…".into(), Vec::new());
    };
    let w = warnings(&n.checks);
    let sentence = step
        .sentence
        .clone()
        .unwrap_or_else(|| "Normalised.".into());
    let mut buttons = vec![button(
        "Change…",
        Kind::Plain,
        !page.g.normalise_change && !page.g.sending,
        "blots-normalise-change-open",
        d.act(|wb| wb.blots_normalise_change(true)),
    )];
    buttons.extend(draw);
    buttons.push(button(
        "Continue",
        Kind::Primary,
        !page.g.sending,
        "guided-continue",
        d.act(|wb| wb.blots_normalise(None, None, None, true)),
    ));
    bar(
        if w == 0 { Mark::Ok } else { Mark::Warn },
        sentence,
        buttons,
    )
}

// ---- Compare groups -------------------------------------------------------

/// The blot for a figure, as drawn, with its Options….
fn blot_figure(page: &Page, d: &Do) -> View {
    let url = page
        .blots
        .figure
        .as_ref()
        .and_then(|f| page.g.shown.get(&super::figure_key(f)).cloned().flatten());
    let waiting = if page.blots.figure.is_some() {
        "Reading the figure…"
    } else {
        "The blot for a figure is cut once the groups are compared."
    };
    column()
        .gap(px(look::GAP_4))
        .w_full()
        .test_id("blots-figure")
        .child(thumbnail_box(url, waiting))
        .child(
            row()
                .justify_center()
                .items_center()
                .gap(px(look::GAP_6))
                .child(t("The blot for a figure"))
                .child(button(
                    "Options…",
                    Kind::Plain,
                    page.blots.figure.is_some() && !page.g.sending,
                    "blots-figure-options",
                    d.act(|wb| wb.blots_figure_options(true)),
                )),
        )
}

/// The blot figure's Options… dialog over the window (Q1378): the figure
/// on the left, the membrane, the proteins' strips, the lanes shown and
/// the taller cut on the right. A choice draws nothing: Preview draws the
/// figure into the previews' folder, Keep cuts it again (until Q1378 a
/// card in the step, cut again by Cut Again). Mounted once beside the
/// window's other cards; only another opening makes it again.
pub fn dialog(wb: &crate::workbench::Workbench) -> AnyElement {
    let wb = wb.clone();
    let options = wb.guide.blot_options;
    let open = computed(move || options.with(|o| o.as_ref().map(|o| o.opened)));
    dynamic(move || {
        open.get()?;
        untracked(|| {
            let s = crate::quick::guided::view::shown(&wb)?;
            s.analysis.blots.as_ref()?.figure.as_ref()?;
            Some(dialog_card(&s))
        })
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

/// The figure's widest and the choices' column.
const FIGURE: f32 = 520.0;
const COLUMN: f32 = 420.0;

fn dialog_card(s: &crate::quick::guided::view::Shown) -> View {
    let options = s.wb.guide.blot_options;
    let status = dynamic(move || {
        let words = options.with(|o| o.as_ref().map(super::BlotOptions::status))?;
        Some(options_dialog::status(words, "blots-figure-status"))
    });
    // The picture: Preview's, else the figure as kept.
    let ps = s.clone();
    let figure = dynamic(move || {
        let open = options.get()?;
        let kept = super::guide::with_page(&ps, |page| {
            page.blots
                .figure
                .as_ref()
                .and_then(|f| page.g.shown.get(&super::figure_key(f)).cloned().flatten())
        })
        .flatten();
        let mut col = view().w(px(FIGURE)).flex_none().gap(px(look::GAP_4)).child(
            thumbnail_box(open.preview.or(kept), waiting_for(open.drawing))
                .test_id("blots-figure-picture"),
        );
        if let Some(note) = open.note {
            col = col.child(line(note, gp().err).test_id("blots-figure-note"));
        }
        Some(col)
    });
    // The choices, made again as they change (pills and ticks only).
    let cs = s.clone();
    let chosen = computed(move || options.with(|o| o.as_ref().map(|o| o.chosen.clone())));
    let column = dynamic(move || {
        let chosen = chosen.get()?;
        let d = Do(Some(cs.wb.clone()));
        super::guide::with_page(&cs, |page| choices(page, &d, &chosen))
    });
    let fs = s.wb.clone();
    let buttons = dynamic(move || {
        let open = options.get()?;
        let busy = open.drawing || open.keeping;
        let (preview, cancel, keep) = (fs.clone(), fs.clone(), fs.clone());
        Some(options_dialog::foot(
            None,
            None,
            options_dialog::Button::new("Preview", !busy, "blots-figure-preview", move || {
                preview.blots_figure_preview()
            }),
            options_dialog::Button::new(
                "Cancel",
                !open.keeping,
                "blots-figure-cancel",
                move || cancel.blots_figure_options(false),
            ),
            options_dialog::Button::new("Keep", !busy, "blots-figure-keep", move || {
                keep.blots_figure_keep()
            }),
        ))
    });
    let cancel = s.wb.clone();
    options_dialog::dialog(options_dialog::Frame {
        id: "blots-options".into(),
        head: options_dialog::head("The blot for a figure".into(), None, status).into_element(),
        figure,
        column,
        width: FIGURE + look::GAP_12 + COLUMN,
        below: None,
        foot: buttons,
        cancel: Rc::new(move || cancel.blots_figure_options(false)),
    })
}

/// The blot figure's choices: the membrane, the proteins' strips, the
/// lanes shown, the taller cut.
fn choices(page: &Page, d: &Do, chosen: &BlotFigureOptions) -> View {
    let b = page.blots;
    let figure = b.figure.as_ref();
    let membrane = chosen
        .membrane
        .or_else(|| figure.map(|f| f.membrane))
        .unwrap_or(1);
    let mut body = column()
        .w(px(COLUMN))
        .flex_none()
        .gap(px(look::GAP_8))
        .test_id("blots-figure-choices");
    if b.membranes.len() > 1 {
        let mut pills = row()
            .gap(px(look::GAP_6))
            .items_center()
            .child(t("Membrane").w(px(110.0)));
        for m in &b.membranes {
            let pick = m.membrane;
            let act = d.act(move |wb| {
                wb.blots_figure_option(move |o, _| {
                    o.membrane = Some(pick);
                    o.lanes.clear();
                    o.proteins.clear();
                })
            });
            pills = pills.child(pill(
                &m.membrane.to_string(),
                m.membrane == membrane,
                move || act(),
            ));
        }
        body = body.child(pills);
    }
    // The proteins' strips: ticked ones shown, in this order.
    let shown: Vec<String> = if chosen.proteins.is_empty() {
        figure
            .filter(|f| f.membrane == membrane)
            .map(|f| f.strips.iter().map(|s| s.protein.clone()).collect())
            .unwrap_or_default()
    } else {
        chosen.proteins.clone()
    };
    let all: Vec<String> = {
        let mut out = shown.clone();
        if let Some(n) = &b.normalise {
            for p in n
                .proteins
                .iter()
                .chain(n.offered.iter().filter_map(|d| match d {
                    BlotDivide::Protein(p) => Some(p),
                    _ => None,
                }))
            {
                if !out.contains(p) {
                    out.push(p.clone());
                }
            }
            if n.offered.contains(&BlotDivide::Total) && !out.iter().any(|p| p == "Total protein") {
                out.push("Total protein".into());
            }
        }
        out
    };
    let mut strips = row()
        .gap(px(look::GAP_8))
        .items_center()
        .flex_wrap()
        .child(t("Strips").w(px(110.0)));
    for name in all {
        let on = shown.contains(&name);
        let act = d.act({
            let name = name.clone();
            let shown = shown.clone();
            move |wb| {
                let mut next = shown.clone();
                if next.contains(&name) {
                    next.retain(|p| *p != name);
                } else {
                    next.push(name.clone());
                }
                wb.blots_figure_option(move |o, _| o.proteins = next)
            }
        });
        strips = strips.child(ticked(&name, on, act));
    }
    body = body.child(strips);
    // The lanes shown: a lane left out draws a dividing line.
    if let Some(m) = b.membranes.iter().find(|m| m.membrane == membrane) {
        let samples: Vec<u32> = m
            .lanes
            .iter()
            .enumerate()
            .filter(|(_, l)| l.holds == BlotLaneHolds::Sample)
            .map(|(i, _)| i as u32)
            .collect();
        let lanes = if chosen.lanes.is_empty() {
            samples.clone()
        } else {
            chosen.lanes.clone()
        };
        let mut ticks = row()
            .gap(px(look::GAP_8))
            .items_center()
            .flex_wrap()
            .child(t("Lanes").w(px(110.0)));
        for l in samples {
            let name = format!("{} {}", l + 1, m.lanes[l as usize].sample);
            let on = lanes.contains(&l);
            let act = d.act({
                let lanes = lanes.clone();
                move |wb| {
                    let mut next = lanes.clone();
                    if next.contains(&l) {
                        next.retain(|x| *x != l);
                    } else {
                        next.push(l);
                        next.sort_unstable();
                    }
                    wb.blots_figure_option(move |o, _| o.lanes = next)
                }
            });
            ticks = ticks.child(ticked(&name, on, act));
        }
        body = body.child(ticks).child(muted(
            "A lane left out leaves a line between the lanes either side of it: it can’t be taken away, since they didn’t sit side by side on the gel.",
        ));
        if !m.marker_sizes.is_empty() {
            let on = chosen.markers;
            let act = d.act(move |wb| wb.blots_figure_option(move |o, _| o.markers = !on));
            body = body.child(ticked(
                "A taller cut, to a marker band above and below (as the Journal of Biological Chemistry asks)",
                on,
                act,
            ));
        }
    }
    body
}

/// Compare groups' Change…: the reference group, the tests, and the fixed
/// point (section 7).
fn change_panel(page: &Page, d: &Do, chosen: &ImageComparison) -> View {
    let levels =
        crate::quick::guided::blots::answer::groups_of(page.blots, chosen.reference.as_deref());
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
                    wb.blots_change(move |c| {
                        c.reference = Some(pick);
                        c.pairs.clear();
                    })
                }),
            )
        })
        .collect();
    let blocked = super::answer::can_block(page.blots);
    let options = [
        (
            "Independent samples (Welch’s t-test or ANOVA)",
            ImageGroupTest::Automatic,
        ),
        ("Each experiment or blot a block", ImageGroupTest::Blocked),
        (
            "Fixed point: each blot divided by its control lanes",
            ImageGroupTest::Fixed,
        ),
    ];
    let label = options
        .iter()
        .find(|(_, t)| *t == chosen.test)
        .map_or(options[0].0, |(l, _)| *l);
    let tests: Vec<(String, bool, Act)> = options
        .into_iter()
        .filter(|(_, test)| blocked || *test == ImageGroupTest::Automatic)
        .map(|(label, test)| {
            (
                label.to_string(),
                chosen.test == test,
                d.act(move |wb| wb.blots_change(move |c| c.test = test)),
            )
        })
        .collect();
    let cancel = d.act(|wb| wb.blots_change_open(false));
    look::on_escape({
        let cancel = cancel.clone();
        move || cancel()
    });
    let mut body = card("Change the comparison", 640.0)
        .test_id("blots-change")
        .child(
            row()
                .gap(px(look::GAP_8))
                .items_center()
                .child(t("Against").w(px(110.0)))
                .child(dropdown(
                    &reference,
                    380.0,
                    "blots-change-reference",
                    groups,
                )),
        )
        .child(muted("Normalise’s folds are of this group too."))
        .child(
            row()
                .gap(px(look::GAP_8))
                .items_center()
                .child(t("Samples").w(px(110.0)))
                .child(dropdown(label, 380.0, "blots-change-test", tests)),
        );
    if chosen.test == ImageGroupTest::Fixed {
        body = body.child(muted(format!(
            "{reference} becomes 1 on every blot, so it has no error bar, and each group is tested against 1. Its own spread is pushed into the other groups (Degasperi and colleagues): blocks are Sandhill’s choice."
        )));
    }
    body.child(
        row()
            .gap(px(look::GAP_6))
            .child(view().flex_1())
            .child(button(
                "Cancel",
                Kind::Plain,
                true,
                "blots-change-cancel",
                cancel,
            ))
            .child(button(
                "Compare Again",
                Kind::Primary,
                !page.g.sending,
                "blots-compare-again",
                d.act(|wb| wb.blots_compare_again()),
            )),
    )
}

/// The samples Explore This Table opens: each group's, from the checks R
/// wrote ("Each group has 3 experiments"), else the comparisons' sizes.
fn explore_samples(facts: &serde_json::Value) -> usize {
    let rows = facts["rows"].as_array().cloned().unwrap_or_default();
    let mut seen = std::collections::BTreeMap::new();
    for r in &rows {
        for (g, n) in [("group", "n_group"), ("reference", "n_reference")] {
            if let (Some(g), Some(n)) = (r[g].as_str(), r[n].as_u64()) {
                seen.insert(g.to_string(), n as usize);
            }
        }
    }
    seen.values().sum()
}

pub fn compare_body(
    page: &Page,
    d: &Do,
    step: &GuidedStep,
    figures: Vec<View>,
    history: Option<View>,
) -> View {
    let p = gp();
    // Out of date, what R made before goes: its last run ended before its
    // figure was drawn, or an earlier step changed. The blot for a figure is
    // the device's and stays.
    let ran = !step.requests.is_empty() && finished(step.status);
    let control = page.blots.normalise.as_ref();
    let control = control.and_then(|n| n.reference.clone());
    let explained = control.as_ref().map_or_else(
        || COMPARE_EXPLAINED.to_string(),
        |control| {
            format!("{COMPARE_EXPLAINED} Each group is compared with {control}, the group Normalise’s folds are of.")
        },
    );
    let head = column()
        .gap(px(look::GAP_8))
        .child(title("Compare groups"))
        .child(prose(explained));
    let mut results = column().gap(px(look::GAP_8));
    if let Some(error) = &page.g.error {
        results = results.child(line(error.clone(), p.err).max_w(px(760.0)));
    }
    let last = super::answer::last_reference(step).filter(|_| !ran);
    if let (Some(last), Some(control)) = (last, &control)
        && last != control
    {
        results = results.child(muted(format!(
            "The last comparison was with {last}. Compare the groups again to see them against {control}."
        )));
    }
    if let Some(sentence) = step.sentence.clone().filter(|_| ran) {
        results = results.child(t(sentence).max_w(px(960.0)));
    }
    if let Some(chosen) = page.g.changing.as_ref() {
        results = results.child(change_panel(page, d, chosen));
    }
    let mut cells = vec![blot_figure(page, d)];
    if ran {
        cells.extend(figures);
    }
    results = results.child(plot_grid(cells));
    let rows = fold_rows(&step.facts);
    if ran && !rows.is_empty() {
        let mut table = table_box().w_full().max_w(px(1100.0)).child(
            table_row(true, false)
                .child(cell(Some(140.0), bold("Protein")))
                .child(cell(None, bold("Comparison")))
                .child(cell(Some(90.0), bold("Fold").text_right()))
                .child(cell(Some(130.0), bold("95% interval").text_right()))
                .child(cell(Some(100.0), bold("p").text_right())),
        );
        for (i, r) in rows.iter().enumerate() {
            let shown_p = r.adjusted.or(r.p);
            table = table.child(
                table_row(false, i % 2 == 1)
                    .test_id(&format!("blots-fold-{i}"))
                    .child(cell(Some(140.0), cell_text(r.target.clone())))
                    .child(cell(None, cell_text(r.comparison.clone())))
                    .child(cell(
                        Some(90.0),
                        cell_text(r.fold.map_or_else(|| "–".into(), fold)).text_right(),
                    ))
                    .child(cell(
                        Some(130.0),
                        cell_text(match (r.low, r.high) {
                            (Some(l), Some(h)) => format!("{} to {}", fold(l), fold(h)),
                            _ => "–".into(),
                        })
                        .text_right(),
                    ))
                    .child(cell(
                        Some(100.0),
                        cell_text(shown_p.map_or_else(|| "–".into(), p_value)).text_right(),
                    )),
            );
        }
        results = results.child(table);
        // Explore This Table (Q1150), as RT-qPCR's.
        let folder = sandhill_proto::BLOTS_COMPARE
            .rsplit_once('/')
            .map_or("results", |(dir, _)| dir);
        results = results.children(crate::quick::guided::images::view::explore_this_table(
            d,
            &step.facts,
            folder,
            "Western blot",
            "Band ÷ loading control",
            explore_samples(&step.facts),
        ));
    } else if !ran {
        results = results.child(muted(
            "Compare the groups: the tests and the figure run in R from each sample’s band ÷ loading control.",
        ));
    }
    if let Some(f) = &page.blots.figure {
        results = results
            .child(button_row(
                button(
                    "Save the Blot Figure…",
                    Kind::Plain,
                    true,
                    "blots-save-figure",
                    d.act(|wb| wb.blots_save_figure()),
                ),
                FIGURE_SAVE,
            ))
            .child(button_row(
                button(
                    "Show the Uncropped Blots",
                    Kind::Plain,
                    true,
                    "blots-uncropped",
                    d.open_file(f.uncropped.clone()),
                ),
                UNCROPPED,
            ));
    }
    let checks: Vec<GuidedCheck> = step.checks.clone();
    let mut notes = column().gap(px(look::GAP_6));
    if ran {
        notes = check_lines(notes.child(notes_head(&checks)), &checks)
            .child(card("What the figure never does", 460.0).child(muted(NEVER_DOES)))
            .child(look_at_note(COMPARE_LOOK));
    }
    notes = notes.children(history);
    split(page.wide, head, results, notes)
}

pub fn compare_footer(page: &Page, d: &Do, step: &GuidedStep) -> View {
    let ran = !step.requests.is_empty() && finished(step.status);
    if !ran {
        return bar(
            Mark::Note,
            "The tests and figure run in R.".into(),
            vec![button(
                "Compare the Groups",
                Kind::Primary,
                page.blots.normalise.is_some() && !page.g.sending,
                "guided-continue",
                d.act(|wb| wb.blots_compare(None)),
            )],
        );
    }
    let rows = fold_rows(&step.facts);
    let mut proteins: Vec<&str> = rows.iter().map(|r| r.target.as_str()).collect();
    proteins.dedup();
    let groups = step.facts["levels"].as_array().map_or(0, Vec::len);
    let n = step
        .checks
        .iter()
        .filter(|c| c.outcome != GuidedOutcome::Pass)
        .count();
    let mut message = format!(
        "{} {} compared across {} groups.",
        proteins.len(),
        if proteins.len() == 1 {
            "protein"
        } else {
            "proteins"
        },
        groups
    );
    match n {
        0 => {}
        1 => message.push_str(" 1 warning."),
        n => message.push_str(&format!(" {n} warnings.")),
    }
    bar(
        if n == 0 { Mark::Ok } else { Mark::Warn },
        message,
        vec![
            button(
                "Change…",
                Kind::Plain,
                page.g.changing.is_none() && !page.g.sending,
                "blots-change-open",
                d.act(|wb| wb.blots_change_open(true)),
            ),
            button(
                "Continue",
                Kind::Primary,
                !page.g.sending,
                "guided-continue",
                d.act(|wb| wb.blots_continue_compare()),
            ),
        ],
    )
}
