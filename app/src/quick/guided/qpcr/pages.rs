//! The RT-qPCR steps' pages and footers (drawn in
//! `docs/design/ui/western-qpcr/`: `plates`, `plates-swap`,
//! `plates-another`, `table-targets`, `table-replicates`, `replicates` and
//! `replicates-far`), made from plain values so they draw without a
//! window. Every line the device worked out comes from the record; every
//! Cq shown is rounded half up (Q1056).

use std::collections::BTreeMap;

use nsh_core::prelude::*;
use nsh_core::{TouchEvent, TouchPhase};
use sandhill_proto::{
    GuidedAnalysis, GuidedCheck, GuidedOutcome, GuidedQpcr, ImageSampleUnit, QpcrColumnRole,
    QpcrFinding, QpcrFindingKind, QpcrLayout, QpcrPlate, QpcrReplicates, QpcrRole, QpcrTable,
    QpcrTableAnswer, QpcrTableLayout, QpcrTargetKind, QpcrWell, qpcr_half_up,
};

use super::run::{COLUMN_ROLES, role_label};
use super::select::{self, Line};
use super::{Asking, ColourBy, Efficiency, QpcrGuide};
use crate::look::{self, FieldLook as _};
use crate::quick::guided::copying::{copied, typed, yes_no};
use crate::quick::guided::images::view::{
    Act, Do, Mark, bar, card, cell, cell_text, dropdown, mark_line, muted, plain_bar, split, tile,
};
use crate::quick::guided::reads::view::{
    scrolling_table, sideways, table_box, table_row, tick, title,
};
use crate::quick::guided::view::{bold, column, look_at_note, prose, row, t};
use crate::quick::view::{field, gp, line, pill, small_button};
use crate::welcome::widgets::Kind;

/// What a page is drawn from.
pub struct Page<'a> {
    pub analysis: &'a GuidedAnalysis,
    pub qpcr: &'a GuidedQpcr,
    pub g: &'a QpcrGuide,
    /// The notes beside the results (a wide step), else under them.
    pub wide: bool,
}

pub const PLATES_EXPLAINED: &str = "Check that Sandhill read each plate as the machine exported it: which well holds which sample and which target. Select wells to change them. Nothing is worked out until the plates are right.";
pub const TABLE_EXPLAINED: &str = "This file is a table, not a machine’s export. Say how it is laid out and what each column holds; Sandhill then checks it as it checks a plate.";
pub const LINKED: &str = "Your files stay where they are: data/ links to them. Moving or deleting them stops this analysis.";
pub const TARGETS_EXPLAINED: &str = "Say which genes are the ones you are asking about and which are reference genes, and how close each comes to doubling every cycle (its efficiency).";
pub const SAMPLES_EXPLAINED: &str = "Say what one sample is and which group each belongs to. A sample is what the tests count: a culture grown on another day, an animal or a person, never a well.";
pub const WELLS_EXPLAINED: &str = "Before anything is worked out: do each sample’s wells agree, are the blanks empty, and does each target give one product?";

/// A Cq or a number of cycles as papers print it.
pub fn hu(x: f64) -> String {
    qpcr_half_up(x, 2)
}

/// "D5–D7" for a run along a row or column, "B2–D5" for every well that
/// holds something (`filled`) in a rectangle (a dragged block, a whole
/// row, column or plate, Q1347), else "A1, B5"; in plate order, with the
/// count.
pub fn selection_line(wells: &[String], filled: &[String]) -> String {
    let mut wells = wells.to_vec();
    select::in_plate_order(&mut wells);
    let n = wells.len();
    let names = match wells.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [first, .., last] if runs(&wells) => format!("{first}–{last}"),
        many => match select::block(many, filled) {
            Some((top_left, bottom_right)) => format!("{top_left}–{bottom_right}"),
            None => many.join(", "),
        },
    };
    format!("{names} · {n} {}", if n == 1 { "well" } else { "wells" })
}

/// A plate's wells that hold something: those its export lists.
fn filled_of(plate: Option<&QpcrPlate>) -> Vec<String> {
    plate
        .map(|p| p.wells.iter().map(|w| w.well.clone()).collect())
        .unwrap_or_default()
}

/// Names, each once, in their first order; past four, the first three and
/// how many more.
fn few(names: Vec<&str>) -> String {
    let mut once: Vec<&str> = Vec::new();
    for name in names {
        if !once.contains(&name) {
            once.push(name);
        }
    }
    match once.len() {
        0..=4 => once.join(", "),
        n => format!("{} and {} more", once[..3].join(", "), n - 3),
    }
}

/// The selected wells' Cqs: each up to six wells, past that their range
/// and how many have none.
fn cq_words(wells: &[&QpcrWell]) -> String {
    if wells.len() <= 6 {
        return wells
            .iter()
            .map(|w| w.cq.map_or_else(|| "no Cq".into(), hu))
            .collect::<Vec<_>>()
            .join(", ");
    }
    let cqs: Vec<f64> = wells.iter().filter_map(|w| w.cq).collect();
    let none = wells.len() - cqs.len();
    let low = cqs.iter().copied().fold(f64::INFINITY, f64::min);
    let high = cqs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let range = if cqs.is_empty() {
        String::new()
    } else if hu(low) == hu(high) {
        hu(low)
    } else {
        format!("{}–{}", hu(low), hu(high))
    };
    match (range.is_empty(), none) {
        (true, _) => "no Cq".into(),
        (false, 0) => range,
        (false, n) => format!("{range}, {n} with no Cq"),
    }
}

/// The wells run along one row or one column without a gap.
fn runs(wells: &[String]) -> bool {
    let places: Vec<(u8, u32)> = wells
        .iter()
        .filter_map(|w| Some((*w.as_bytes().first()?, w[1..].parse().ok()?)))
        .collect();
    if places.len() != wells.len() || places.len() < 2 {
        return false;
    }
    let same_row = places
        .windows(2)
        .all(|p| p[0].0 == p[1].0 && p[1].1 == p[0].1 + 1);
    let same_col = places
        .windows(2)
        .all(|p| p[0].1 == p[1].1 && p[1].0 == p[0].0 + 1);
    same_row || same_col
}

/// A pasted layout: rows of a spreadsheet (8 of 12, or 16 of 24), each
/// cell a well's sample; NTC, No-RT, water and blank name the blanks. A
/// heading row of 1, 2, 3… and a first column of A, B, C… are skipped.
pub fn parse_layout(text: &str, size: u32) -> Result<Vec<(String, String, QpcrRole)>, String> {
    parse_layout_on(text, size, 1)
}

/// As [`parse_layout`], and `design/plate-layout.tsv` as Experiment design
/// writes it (phase 5): the rows of planned plate `plate`.
pub fn parse_layout_on(
    text: &str,
    size: u32,
    plate: u32,
) -> Result<Vec<(String, String, QpcrRole)>, String> {
    let header: Vec<&str> = text
        .lines()
        .next()
        .unwrap_or_default()
        .split('\t')
        .map(str::trim)
        .collect();
    if header == sandhill_proto::PLATE_LAYOUT_COLUMNS {
        let mut out = Vec::new();
        for line in text.lines().skip(1) {
            let cells: Vec<&str> = line.split('\t').map(str::trim).collect();
            if cells.first().and_then(|c| c.parse::<u32>().ok()) != Some(plate) {
                continue;
            }
            let role = match cells.get(2).copied().unwrap_or_default() {
                "ntc" => QpcrRole::Ntc,
                "no-rt" => QpcrRole::NoRt,
                "standard" => QpcrRole::Standard,
                _ => QpcrRole::Sample,
            };
            if let Some(well) = cells.get(1).filter(|w| !w.is_empty()) {
                out.push((
                    well.to_string(),
                    cells.get(3).copied().unwrap_or_default().to_string(),
                    role,
                ));
            }
        }
        if out.is_empty() {
            return Err(format!("The layout has no plate {plate}."));
        }
        return Ok(out);
    }
    let (rows, cols) = if size == 384 { (16, 24) } else { (8, 12) };
    let split = |line: &str| -> Vec<String> {
        let sep = if line.contains('\t') {
            '\t'
        } else if line.contains(';') {
            ';'
        } else {
            ','
        };
        line.split(sep).map(|c| c.trim().to_string()).collect()
    };
    let mut lines: Vec<Vec<String>> = text
        .lines()
        .map(split)
        .filter(|cells| cells.iter().any(|c| !c.is_empty()))
        .collect();
    if lines.first().is_some_and(|first| {
        first
            .iter()
            .filter(|c| !c.is_empty())
            .all(|c| c.parse::<u32>().is_ok())
    }) {
        lines.remove(0);
    }
    let lettered = lines.iter().all(|l| {
        l.first()
            .is_some_and(|c| c.len() == 1 && c.as_bytes()[0].is_ascii_uppercase())
    });
    if lettered {
        for l in &mut lines {
            l.remove(0);
        }
    }
    if lines.is_empty() {
        return Err("Paste the plate's layout: its rows, copied from a spreadsheet.".into());
    }
    if lines.len() > rows || lines.iter().any(|l| l.len() > cols) {
        return Err(format!(
            "The pasted layout is larger than the plate: {rows} rows of {cols} at most."
        ));
    }
    let mut out = Vec::new();
    for (r, l) in lines.iter().enumerate() {
        for (c, name) in l.iter().enumerate() {
            if name.is_empty() {
                continue;
            }
            let lower: String = name
                .to_lowercase()
                .chars()
                .filter(|c| c.is_alphanumeric())
                .collect();
            let role = match lower.as_str() {
                "ntc" | "water" | "h2o" | "blank" | "notemplate" => QpcrRole::Ntc,
                "nort" | "nrt" | "rt" | "minusrt" => QpcrRole::NoRt,
                _ => QpcrRole::Sample,
            };
            let sample = if role == QpcrRole::Sample {
                name.clone()
            } else {
                String::new()
            };
            out.push((
                format!("{}{}", (b'A' + r as u8) as char, c + 1),
                sample,
                role,
            ));
        }
    }
    if out.is_empty() {
        return Err("The pasted layout names no well.".into());
    }
    Ok(out)
}

fn guess_tag() -> View {
    let p = gp();
    view()
        .px(px(look::GAP_4))
        .rounded(px(look::CONTROL_RADIUS))
        .bg(p.ink(look::ROW_HOVER))
        .flex_none()
        .test_id("qpcr-guess")
        .child(
            text("Guess")
                .select_none()
                .text_size(move || px(look::caption()))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.muted),
        )
}

fn button(label: &str, kind: Kind, on: bool, id: &str, act: Act) -> View {
    small_button(label, kind, on, move || act()).test_id(id)
}

/// The colours of the plate's targets, samples or groups (data colours,
/// never the accent).
const TINTS: [u32; 9] = [
    0x3C5488, 0xF39B7F, 0x00A087, 0xE64B35, 0x4DBBD5, 0x8491B4, 0x91D1C2, 0x7E6148, 0xB09C85,
];

fn tint(ix: usize) -> AdaptiveColor {
    let c = TINTS[ix % TINTS.len()];
    look::both_a(c, 0.22, c, 0.34)
}

fn swatch_of(ix: usize) -> View {
    let c = TINTS[ix % TINTS.len()];
    view()
        .size(px(10.0))
        .flex_none()
        .rounded(px(3.0))
        .bg(look::both_a(c, 0.75, c, 0.8))
}

fn notes_head(checks: &[GuidedCheck]) -> View {
    let n = checks
        .iter()
        .filter(|c| c.outcome == GuidedOutcome::Warning)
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

// ---- Your plates ---------------------------------------------------------

fn summary_line(q: &GuidedQpcr) -> String {
    let wells: usize = q.plates.iter().map(|p| p.wells.len()).sum();
    let n = q.plates.len();
    let machine = q
        .plates
        .iter()
        .find_map(|p| p.machine.clone())
        .unwrap_or_else(|| "the machine".into());
    if q.plates.iter().all(|p| p.layout == QpcrLayout::Table) {
        format!(
            "{n} {}, {wells} wells",
            if n == 1 { "table" } else { "tables" }
        )
    } else {
        format!(
            "{n} {}, {wells} wells in use, from {}{}",
            if n == 1 { "plate" } else { "plates" },
            sandhill_proto::with_article(&machine),
            // Phase 5: the wells took their names from the plate layout.
            if q.from_plan.is_empty() {
                ""
            } else {
                ", named from the plan"
            }
        )
    }
}

fn file_name(file: &str) -> &str {
    file.rsplit('/').next().unwrap_or(file)
}

/// Plates still waiting for Sample and Target (Q1044).
fn swap_pending<'a>(q: &'a GuidedQpcr, g: &QpcrGuide) -> Vec<&'a QpcrPlate> {
    q.plates
        .iter()
        .filter(|p| {
            p.swap.is_some()
                && g.edits
                    .plates
                    .iter()
                    .find(|a| a.plate == p.id)
                    .and_then(|a| a.swap)
                    .is_none()
        })
        .collect()
}

fn swapped(q: &GuidedQpcr) -> usize {
    q.plates
        .iter()
        .filter(|p| {
            p.swap.is_some()
                && q.edits
                    .plates
                    .iter()
                    .any(|a| a.plate == p.id && a.swap == Some(true))
        })
        .count()
}

/// The box Your plates opens with when Sample and Target look the wrong
/// way round (drawing `plates-swap`).
fn swap_box(page: &Page, d: &Do) -> Option<View> {
    let pending = swap_pending(page.qpcr, page.g);
    let first = pending.first()?.swap.as_ref()?;
    let p = gp();
    let n = pending.len();
    let all = n == page.qpcr.plates.len() && n > 1;
    let what = if all {
        format!("all {n} plates")
    } else if n == 1 {
        "1 plate".into()
    } else {
        format!("{n} plates")
    };
    let names = match first.names.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [a, .., z] => format!("{a} to {z}"),
    };
    let places = first.places.join(", ");
    Some(
        view()
            .gap(px(look::GAP_6))
            .p(px(look::GAP_8))
            .rounded(px(look::RADIUS))
            .border(px(look::HAIRLINE))
            .border_color(p.line)
            .max_w(px(860.0))
            .test_id("qpcr-swap")
            .child(mark_line(
                Mark::Warn,
                format!("Sample and Target look the wrong way round on {what}"),
                false,
            ))
            .child(prose(format!(
                "The Target column holds {} names, {names}, and the Sample column only {places}. Swap them, and each plate’s wells take the target in its row below, guessed from the file’s name.",
                first.names.len()
            )))
            .child(
                row()
                    .gap(px(look::GAP_8))
                    .child(button(
                        "Keep Them as Read",
                        Kind::Plain,
                        !page.g.sending,
                        "qpcr-keep",
                        d.act(|wb| wb.qpcr_swap(false)),
                    ))
                    .child(button(
                        "Swap Sample and Target",
                        Kind::Primary,
                        !page.g.sending,
                        "qpcr-swap-them",
                        d.act(|wb| wb.qpcr_swap(true)),
                    ))
                    .child(muted("Kept in the record; Undo the Swap puts them back.")),
            ),
    )
}

/// The files: how each was read, its wells, and a plate's one target.
fn files_table(page: &Page, d: &Do) -> View {
    let q = page.qpcr;
    let pending = !swap_pending(q, page.g).is_empty();
    let mut table = table_box()
        .w_full()
        .test_id("qpcr-files")
        .max_w(px(1000.0))
        .child(
            table_row(true, false)
                .child(cell(None, bold("File")))
                .child(cell(Some(150.0), bold("Read as")))
                .child(cell(Some(80.0), bold("Wells")))
                .child(cell(
                    Some(180.0),
                    bold(if pending {
                        "The Target column holds"
                    } else {
                        "Targets"
                    }),
                ))
                .child(cell(Some(200.0), bold("Target on this plate"))),
        );
    for (i, plate) in q.plates.iter().enumerate() {
        let targets: Vec<String> = {
            let mut seen: Vec<String> = Vec::new();
            for w in plate.wells.iter().filter(|w| w.role == QpcrRole::Sample) {
                if !w.target.is_empty() && !seen.contains(&w.target) {
                    seen.push(w.target.clone());
                }
            }
            seen
        };
        let holds = match (&plate.swap, pending) {
            (Some(s), true) => format!("{} sample names", s.names.len()),
            _ if targets.is_empty() => "none".into(),
            _ => targets.join(", "),
        };
        let typed = page.g.plate_target(&plate.id).map(|field_value| {
            let saved = q
                .edits
                .plates
                .iter()
                .find(|a| a.plate == plate.id)
                .and_then(|a| a.target.clone());
            let guessed = saved.is_none() && plate.target_guess.is_some();
            let submit = d.act(|wb| wb.qpcr_save_targets_typed());
            row()
                .gap(px(look::GAP_4))
                .child(
                    field(field_value, "Type its target")
                        .w(px(120.0))
                        .test_id(&format!("qpcr-plate-target-{}", i + 1))
                        .on_submit(move |_: &str| submit()),
                )
                .child(typed(field_value))
                .children(guessed.then(guess_tag))
        });
        let wells = plate.wells.len().to_string();
        let mut r = table_row(false, i % 2 == 1)
            .child(cell(
                None,
                cell_text(match &plate.sheet {
                    Some(sheet) => format!("{} · {sheet}", file_name(&plate.file)),
                    None => file_name(&plate.file).to_string(),
                }),
            ))
            .child(cell(Some(150.0), cell_text(plate.layout.label())))
            .child(cell(Some(80.0), cell_text(wells)))
            .child(cell(Some(180.0), cell_text(holds)));
        r = match typed {
            Some(v) => r.child(cell(Some(200.0), v)),
            None => r.child(cell(Some(200.0), t("–").text_color(gp().muted))),
        };
        table = table.child(r);
    }
    scrolling_table(table, 750.0)
}

fn plate_pills(page: &Page, d: &Do) -> View {
    let q = page.qpcr;
    let mut plates = row().gap(px(look::GAP_2));
    for (i, plate) in q.plates.iter().enumerate() {
        let act = d.act(move |wb| wb.qpcr_show_plate(i));
        let label = if plate.layout == QpcrLayout::Table {
            format!("Table {}", i + 1)
        } else {
            format!("Plate {}", i + 1)
        };
        plates = plates.child(pill(&label, page.g.plate == i, move || act()));
    }
    let mut r = row().gap(px(look::GAP_8)).child(plates);
    let shown = q.plates.get(page.g.plate);
    if shown.is_some_and(|p| p.table.is_none()) {
        r = r.child(muted("Colour by"));
        let mut by = row().gap(px(look::GAP_2));
        for (label, choice) in [
            ("Target", ColourBy::Target),
            ("Sample", ColourBy::Sample),
            ("Group", ColourBy::Group),
        ] {
            let act = d.act(move |wb| wb.qpcr_colour_by(choice));
            by = by.child(pill(label, page.g.colour_by == choice, move || act()));
        }
        r = r.child(by).child(view().flex_1());
        // Phase 5: the plate layout's names back, over any changed here.
        if shown.is_some_and(|p| q.from_plan.iter().any(|(id, _)| *id == p.id)) {
            r = r.child(button(
                "Use the Plate Layout Again",
                Kind::Plain,
                !page.g.sending,
                "qpcr-plan-again",
                d.act(|wb| wb.qpcr_plan_again()),
            ));
        }
        r = r.child(button(
            "Paste a Layout…",
            Kind::Plain,
            page.g.pasting.is_none(),
            "qpcr-paste",
            d.act(|wb| wb.qpcr_paste(true)),
        ));
    }
    r
}

/// The value a well is coloured by.
fn colour_key(page: &Page, w: &QpcrWell) -> String {
    match page.g.colour_by {
        ColourBy::Target => w.target.clone(),
        ColourBy::Sample => w.sample.clone(),
        ColourBy::Group => page
            .qpcr
            .samples
            .rows
            .iter()
            .find(|r| r.sample == w.sample)
            .and_then(|r| {
                r.factors
                    .get(page.qpcr.samples.group_factor.as_deref().unwrap_or("group"))
                    .cloned()
            })
            .unwrap_or_default(),
    }
}

/// The plate as it was pipetted: each well's sample and Cq, coloured by
/// target, sample or group (drawing `plates`).
fn plate_grid(page: &Page, plate: &QpcrPlate, d: &Do) -> View {
    let big = plate.size == Some(384);
    let (rows, cols) = if big { (16u8, 24u32) } else { (8u8, 12u32) };
    // A well's size follows the Interface size: a row and a half high.
    let (w, h) = if big { (1.5, 1.05) } else { (2.35, 1.35) };
    let mut keys: Vec<String> = Vec::new();
    for well in &plate.wells {
        let k = colour_key(page, well);
        if !k.is_empty() && !keys.contains(&k) {
            keys.push(k);
        }
    }
    let mut legend = row().gap(px(look::GAP_8));
    for (ix, key) in keys.iter().enumerate().take(12) {
        legend = legend.child(
            row()
                .gap(px(look::GAP_4))
                .child(swatch_of(ix))
                .child(t(key.clone())),
        );
    }
    column()
        .gap(px(look::GAP_6))
        .child(
            sideways()
                .w_full()
                .child(grid_rows(page, plate, d, rows, cols, w, h, &keys)),
        )
        .child(legend)
        .child(muted(
            "NTC has water in place of the sample; No-RT is RNA never copied into DNA. –: no Cq.",
        ))
}

/// A drag across the plate while the mouse is down (Q1347): the well it
/// started on, the well under it now, whether ⌘ adds it to the selection,
/// whether it has left its first well, and whether the button is still
/// down. Kept in the grid alone, so the page is drawn again once, when it
/// is let go.
#[derive(Clone, Copy, Debug, PartialEq)]
struct PlateDrag {
    from: (u8, u32),
    to: (u8, u32),
    add: bool,
    moved: bool,
    down: bool,
}

impl PlateDrag {
    fn spans(&self, (row, column): (u8, u32)) -> bool {
        (self.from.0.min(self.to.0)..=self.from.0.max(self.to.0)).contains(&row)
            && (self.from.1.min(self.to.1)..=self.from.1.max(self.to.1)).contains(&column)
    }
}

/// The well a drag is over: from the well it started on, `at`, and where
/// the pointer is in that well, by the wells' size and the gap between
/// them, kept on the plate.
fn well_under(at: (u8, u32), x: f32, y: f32, step: (f32, f32), size: (u8, u32)) -> (u8, u32) {
    let columns = (x / step.0).floor() as i64;
    let rows = (y / step.1).floor() as i64;
    (
        (i64::from(at.0) + rows).clamp(0, i64::from(size.0) - 1) as u8,
        (i64::from(at.1) + columns).clamp(1, i64::from(size.1)) as u32,
    )
}

/// A row letter, a column number or the corner as a button (Q1347): the
/// rows' hover wash and the arrow, when its line holds a well.
fn header_cell(cell: View, line: Line, holds: bool, d: &Do, id: String) -> View {
    if !holds {
        return cell;
    }
    let p = gp();
    let act = d.act(move |wb| wb.qpcr_select_line(line));
    cell.rounded(px(look::CONTROL_RADIUS))
        .hover(move |s| s.bg(p.ink(look::ROW_HOVER)))
        .role(AccessibilityRole::Button)
        .label(line.label())
        .test_id(&id)
        .on_press(move || act())
}

#[allow(clippy::too_many_arguments)]
fn grid_rows(
    page: &Page,
    plate: &QpcrPlate,
    d: &Do,
    rows: u8,
    cols: u32,
    w: f32,
    h: f32,
    keys: &[String],
) -> View {
    let p = gp();
    let by_name: BTreeMap<&str, &QpcrWell> =
        plate.wells.iter().map(|w| (w.well.as_str(), w)).collect();
    let places: Vec<(u8, u32)> = plate
        .wells
        .iter()
        .filter_map(|w| select::place(&w.well))
        .collect();
    let drag: Signal<Option<PlateDrag>> = signal(None);
    let commit = d.act(move |wb| {
        if let Some(dr) = drag.get_untracked() {
            wb.qpcr_drag_select(dr.from, dr.to, dr.add);
        }
    });
    let mut grid = view().gap(px(look::GAP_2)).test_id("qpcr-plate");
    let corner = header_cell(
        view().w(px(18.0)),
        Line::Plate,
        !places.is_empty(),
        d,
        "qpcr-plate-all".into(),
    );
    let mut head = view().flex_row().gap(px(look::GAP_2)).child(corner);
    for c in 1..=cols {
        let cell = view()
            .w(move || px(look::row() * w))
            .items_center()
            .child(t(c.to_string()).text_color(p.muted));
        head = head.child(header_cell(
            cell,
            Line::Column(c),
            places.iter().any(|at| at.1 == c),
            d,
            format!("qpcr-col-{c}"),
        ));
    }
    grid = grid.child(head);
    for r in 0..rows {
        let letter = (b'A' + r) as char;
        let letter_cell = view()
            .w(px(18.0))
            .justify_center()
            .items_center()
            .child(t(letter.to_string()).text_color(p.muted));
        let mut line_view = view().flex_row().gap(px(look::GAP_2)).child(header_cell(
            letter_cell,
            Line::Row(r),
            places.iter().any(|at| at.0 == r),
            d,
            format!("qpcr-row-{letter}"),
        ));
        for c in 1..=cols {
            let name = format!("{letter}{c}");
            let at = (r, c);
            let selected = page.g.selected.contains(&name);
            let held = by_name.get(name.as_str()).copied();
            let filled = held.is_some();
            // Phase 5: the export and the plate layout differ here.
            let differs = page
                .qpcr
                .plan_differs
                .iter()
                .any(|x| x.plate == plate.id && x.well == name);
            // Selected as it shows: while a drag is under way, the wells it
            // spans (with ⌘, the selection as well); otherwise the selection.
            let shown = move || match drag.get() {
                Some(dr) if dr.down && dr.moved && filled => dr.spans(at) || (dr.add && selected),
                _ => selected,
            };
            let commit = commit.clone();
            let mut box_ = view()
                .w(move || px(look::row() * w))
                .h(move || px(look::row() * h))
                .flex_none()
                .rounded(px(look::CONTROL_RADIUS))
                .items_center()
                .justify_center()
                .overflow_hidden()
                .border(move || {
                    px(if shown() || differs {
                        2.0
                    } else {
                        look::HAIRLINE
                    })
                })
                .border_color(move || {
                    if shown() {
                        look::accent_mark()
                    } else if differs {
                        p.warn
                    } else {
                        p.line
                    }
                })
                .test_id(&format!("qpcr-well-{name}"))
                // A drag may start on any well, an empty one too; only the
                // wells that hold something are selected.
                .on_touch(move |e: &TouchEvent| {
                    let Some(point) = e.points.iter().find(|p| p.changed).or(e.points.first())
                    else {
                        return;
                    };
                    match e.phase {
                        TouchPhase::Start => drag.set(Some(PlateDrag {
                            from: at,
                            to: at,
                            add: e.modifiers.cmd,
                            moved: false,
                            down: true,
                        })),
                        TouchPhase::Move => {
                            let step =
                                (look::row() * w + look::GAP_2, look::row() * h + look::GAP_2);
                            let to = well_under(
                                at,
                                point.location.x.0,
                                point.location.y.0,
                                step,
                                (rows, cols),
                            );
                            if let Some(dr) = drag.get_untracked()
                                && dr.down
                                && dr.to != to
                            {
                                drag.set(Some(PlateDrag {
                                    to,
                                    moved: dr.moved || to != dr.from,
                                    ..dr
                                }));
                            }
                        }
                        TouchPhase::End => {
                            if let Some(dr) = drag.get_untracked()
                                && dr.down
                            {
                                drag.set(Some(PlateDrag { down: false, ..dr }));
                                if dr.moved {
                                    commit();
                                }
                            }
                        }
                        TouchPhase::Cancel => drag.set(None),
                    }
                });
            match held {
                Some(well) => {
                    let key = colour_key(page, well);
                    if let Some(ix) = keys.iter().position(|k| *k == key) {
                        box_ = box_.bg(tint(ix));
                    }
                    let top = if well.role.is_blank() || well.sample.is_empty() {
                        well.role.label().to_string()
                    } else {
                        well.sample.clone()
                    };
                    let value = well.cq.map_or_else(|| "–".to_string(), hu);
                    let toggle = d.act(move |wb| wb.qpcr_select(name.clone()));
                    box_ = box_
                        .accessibility_state(move || AccessibilityState {
                            selected: shown(),
                            ..Default::default()
                        })
                        // The texts take no pointer, so a drag's place is
                        // read in the well itself.
                        .child(
                            t(top)
                                .text_color(p.muted)
                                .number_of_lines(1)
                                .text_overflow(nsh_core::EllipsizeMode::Tail)
                                .pointer_events(PointerEvents::None),
                        )
                        .child(
                            t(value)
                                .font_weight(FontWeight::SEMIBOLD)
                                .pointer_events(PointerEvents::None),
                        )
                        // A click puts the well in or out; the end of a drag
                        // that left its first well has set the selection.
                        .on_press(move |e: &PressEvent| {
                            if e.clicks == 0 || !drag.get_untracked().is_some_and(|dr| dr.moved) {
                                toggle();
                            }
                        });
                }
                None => box_ = box_.bg(p.ink(2.0)),
            }
            line_view = line_view.child(box_);
        }
        grid = grid.child(line_view);
    }
    grid
}

/// The selected wells: what they hold, and the changes they can take.
fn selection(page: &Page, plate: &QpcrPlate, d: &Do) -> Option<View> {
    if page.g.selected.is_empty() {
        return None;
    }
    let mut wells: Vec<&QpcrWell> = plate
        .wells
        .iter()
        .filter(|w| page.g.selected.contains(&w.well))
        .collect();
    wells.sort_by_key(|w| select::place(&w.well).unwrap_or((u8::MAX, u32::MAX)));
    let samples = few(wells.iter().map(|w| w.sample.as_str()).collect());
    let targets = few(wells.iter().map(|w| w.target.as_str()).collect());
    let role = wells.first().map(|w| w.role).unwrap_or_default();
    let cqs = cq_words(&wells);
    let filled = filled_of(Some(plate));
    let roles: Vec<(String, bool, Act)> = [
        QpcrRole::Sample,
        QpcrRole::Ntc,
        QpcrRole::NoRt,
        QpcrRole::Standard,
        QpcrRole::NotUsed,
    ]
    .into_iter()
    .map(|r| {
        (
            r.label().to_string(),
            r == role,
            d.act(move |wb| wb.qpcr_set_role(r)),
        )
    })
    .collect();
    let mut v = column().gap(px(look::GAP_6)).child(
        row()
            .gap(px(look::GAP_8))
            .test_id("qpcr-selection")
            .child(bold(selection_line(&page.g.selected, &filled)))
            .child(muted("Sample"))
            .child(t(samples))
            .child(muted("Target"))
            .child(t(targets))
            .child(muted("Holds"))
            .child(dropdown(role.label(), 110.0, "qpcr-holds", roles))
            .child(muted("Cq"))
            .child(t(cqs))
            .child(button(
                "Change the Sample…",
                Kind::Plain,
                true,
                "qpcr-change-sample",
                d.act(|wb| wb.qpcr_ask(Some(Asking::Sample))),
            ))
            .child(button(
                "These Wells Are Another Target…",
                Kind::Plain,
                true,
                "qpcr-another-target",
                d.act(|wb| wb.qpcr_ask(Some(Asking::AnotherTarget))),
            ))
            .child(button(
                "Clear",
                Kind::Plain,
                true,
                "qpcr-clear",
                d.act(|wb| wb.qpcr_clear_selection()),
            )),
    );
    if let Some((asking, value)) = page.g.asking {
        let names = selection_line(&page.g.selected, &filled);
        let names = names.split(" · ").next().unwrap_or_default().to_string();
        let n = page.g.selected.len();
        let (question, verb, placeholder) = match asking {
            Asking::AnotherTarget => (
                format!("Which target do {names} hold?"),
                format!("Change {n} {}", if n == 1 { "Well" } else { "Wells" }),
                "Its target",
            ),
            Asking::Sample => (
                format!("Which sample do {names} hold?"),
                format!("Change {n} {}", if n == 1 { "Well" } else { "Wells" }),
                "Its sample",
            ),
        };
        let cancel = d.act(|wb| wb.qpcr_ask(None));
        let change = d.act(|wb| wb.qpcr_change_wells());
        let submit = change.clone();
        look::on_escape({
            let cancel = cancel.clone();
            move || cancel()
        });
        v = v.child(
            row()
                .gap(px(look::GAP_8))
                .test_id("qpcr-asking")
                .child(t(question))
                .child(
                    field(value, placeholder)
                        .w(px(140.0))
                        .test_id("qpcr-asking-field")
                        .on_submit(move |_: &str| submit()),
                )
                .child(button("Cancel", Kind::Plain, true, "qpcr-asking-cancel", cancel))
                .child(button(&verb, Kind::Plain, !page.g.sending, "qpcr-asking-change", change))
                .children((asking == Asking::AnotherTarget).then(|| {
                    muted("A target new to this analysis: Targets asks whether it is used. The Cq stays the machine’s.")
                })),
        );
    }
    Some(v)
}

fn paste_box(page: &Page, d: &Do) -> Option<View> {
    let value = page.g.pasting?;
    let preview = parse_layout(&value.get(), 96)
        .map(|cells| format!("{} wells named.", cells.len()))
        .unwrap_or_else(|e| e);
    Some(
        column()
            .gap(px(look::GAP_6))
            .test_id("qpcr-paste-box")
            .child(muted(
                "Paste the plate's layout from a spreadsheet: 8 rows of 12, each cell the well's sample; NTC and No-RT name the blanks.",
            ))
            .child(
                nsh_core::element::input()
                    .multiline(true)
                    .value(move || value.get())
                    .on_change(move |text: &str| value.set(text.to_string()))
                    .h(px(120.0))
                    .w_full()
                    .max_w(px(760.0))
                    .px(px(look::GAP_8))
                    .py(px(look::GAP_4))
                    .field_look()
                    .text_size(move || px(look::small()))
                    .test_id("qpcr-paste-field"),
            )
            .child(
                row()
                    .gap(px(look::GAP_8))
                    .child(muted(preview))
                    .child(button(
                        "Cancel",
                        Kind::Plain,
                        true,
                        "qpcr-paste-cancel",
                        d.act(|wb| wb.qpcr_paste(false)),
                    ))
                    .child(button(
                        "Use This Layout",
                        Kind::Plain,
                        !page.g.sending,
                        "qpcr-paste-apply",
                        d.act(|wb| wb.qpcr_paste_apply()),
                    )),
            ),
    )
}

/// The changes made by hand, each with Undo.
fn changes(page: &Page, d: &Do) -> Option<View> {
    let edits = &page.qpcr.edits.wells;
    if edits.is_empty() {
        return None;
    }
    let mut v = column().gap(px(look::GAP_4)).child(bold("Changed by hand"));
    for (at, e) in edits.iter().enumerate() {
        let plate = page
            .qpcr
            .plates
            .iter()
            .position(|p| p.id == e.plate)
            .map_or_else(
                || "A plate set aside".to_string(),
                |i| format!("Plate {}", i + 1),
            );
        let what = match (&e.target, &e.sample, e.role) {
            (Some(target), _, _) if e.another_target => format!("another target, {target}"),
            (Some(target), _, _) => format!("target {target}"),
            (_, Some(sample), Some(role)) if role != QpcrRole::Sample => {
                format!(
                    "{}{}",
                    role.label(),
                    if sample.is_empty() {
                        String::new()
                    } else {
                        format!(", {sample}")
                    }
                )
            }
            (_, Some(sample), _) => format!("sample {sample}"),
            (_, _, Some(role)) => role.label().to_string(),
            _ => "changed".into(),
        };
        let undo = d.act(move |wb| wb.qpcr_undo_edit(at));
        v = v.child(
            row()
                .gap(px(look::GAP_8))
                .child(t(format!(
                    "{plate}, {}: {what}",
                    selection_line(
                        &e.wells,
                        &filled_of(page.qpcr.plates.iter().find(|p| p.id == e.plate))
                    )
                )))
                .child(button(
                    "Undo",
                    Kind::Plain,
                    !page.g.sending,
                    &format!("qpcr-undo-{at}"),
                    undo,
                )),
        );
    }
    Some(v)
}

/// A table's column chooser (drawings `table-targets` and
/// `table-replicates`): how it is laid out, what each column holds, and
/// for replicate columns, what they are (Q1055: always asked).
fn table_chooser(page: &Page, plate: &QpcrPlate, table: &QpcrTable, d: &Do) -> View {
    let answer: QpcrTableAnswer = page
        .g
        .edits
        .tables
        .iter()
        .find(|t| t.plate == plate.id)
        .cloned()
        .unwrap_or_else(|| table.guess.clone());
    let id = plate.id.clone();
    let mut layouts = row().gap(px(look::GAP_2));
    for (label, layout) in [
        ("One row per well", QpcrTableLayout::Long),
        ("One column per target", QpcrTableLayout::PerTarget),
        ("One column per replicate", QpcrTableLayout::PerReplicate),
    ] {
        let id = id.clone();
        let act = d.act(move |wb| wb.qpcr_table_layout(id.clone(), layout));
        layouts = layouts.child(pill(label, answer.layout == layout, move || act()));
    }
    let mut v = column()
        .gap(px(look::GAP_8))
        .test_id("qpcr-table")
        .child(muted(format!(
            "{} · {} lines · {} columns{}",
            file_name(&plate.file),
            table.lines,
            table.columns.len(),
            if table.notes.is_empty() {
                String::new()
            } else {
                format!(" · read as {}", table.notes.join(", "))
            }
        )))
        .child(
            row()
                .gap(px(look::GAP_8))
                .child(t("Laid out as"))
                .child(layouts)
                .children((!answer.confirmed).then(guess_tag)),
        );
    let mut rows = table_box().w_full().max_w(px(800.0)).child(
        table_row(true, false)
            .child(cell(Some(160.0), bold("Column in the file")))
            .child(cell(Some(200.0), bold("First values")))
            .child(cell(Some(190.0), bold("It holds")))
            .child(cell(None, bold("Target"))),
    );
    for (i, column_) in answer.columns.iter().enumerate() {
        let first = table
            .columns
            .iter()
            .find(|c| c.name == column_.name)
            .map(|c| c.first.join(", "))
            .unwrap_or_default();
        let items: Vec<(String, bool, Act)> = COLUMN_ROLES
            .iter()
            .map(|(role, label)| {
                let (id, role) = (id.clone(), *role);
                (
                    label.to_string(),
                    role == column_.role,
                    d.act(move |wb| wb.qpcr_table_column(id.clone(), i, role)),
                )
            })
            .collect();
        let target = match (&column_.target, column_.role, answer.layout) {
            (Some(target), QpcrColumnRole::Cq, QpcrTableLayout::PerTarget) => target.clone(),
            _ => "–".into(),
        };
        rows = rows.child(
            table_row(false, i % 2 == 1)
                .child(cell(Some(160.0), cell_text(column_.name.clone())))
                .child(cell(Some(200.0), cell_text(first)))
                .child(cell(
                    Some(190.0),
                    row()
                        .gap(px(look::GAP_4))
                        .child(dropdown(
                            role_label(column_.role),
                            140.0,
                            &format!("qpcr-column-{i}"),
                            items,
                        ))
                        .children((!answer.confirmed).then(guess_tag)),
                ))
                .child(cell(None, cell_text(target))),
        );
    }
    v = v.child(scrolling_table(rows, 670.0));
    if answer.layout == QpcrTableLayout::PerReplicate {
        let cqs: Vec<String> = answer
            .columns
            .iter()
            .filter(|c| c.role == QpcrColumnRole::Cq)
            .map(|c| c.name.clone())
            .collect();
        let named = match cqs.as_slice() {
            [] => "the Cq columns".to_string(),
            [one] => one.clone(),
            [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
        };
        let (a, b) = (id.clone(), id.clone());
        let wells = d.act(move |wb| wb.qpcr_table_replicates(a.clone(), QpcrReplicates::Wells));
        let experiments =
            d.act(move |wb| wb.qpcr_table_replicates(b.clone(), QpcrReplicates::Experiments));
        let picked = |r: QpcrReplicates| answer.replicates == Some(r);
        v = v.child(
            view()
                .gap(px(look::GAP_6))
                .p(px(look::GAP_8))
                .rounded(px(look::RADIUS))
                .border(px(look::HAIRLINE))
                .border_color(gp().line)
                .max_w(px(860.0))
                .test_id("qpcr-replicates-ask")
                .child(mark_line(
                    if answer.replicates.is_none() {
                        Mark::Warn
                    } else {
                        Mark::Ok
                    },
                    format!("What are {named}?"),
                    false,
                ))
                .child(prose(
                    "Sandhill can’t tell from the table, and the answer decides what one sample is: one sample’s wells measured again are averaged into one value; separate experiments are each a sample of their own, which the tests count.",
                ))
                .child(
                    row()
                        .gap(px(look::GAP_8))
                        .child(pill("Repeat Wells of One Sample", picked(QpcrReplicates::Wells), move || wells()))
                        .child(pill("Separate Experiments", picked(QpcrReplicates::Experiments), move || experiments())),
                ),
        );
    }
    let samples: std::collections::BTreeSet<&str> =
        plate.wells.iter().map(|w| w.sample.as_str()).collect();
    let targets: std::collections::BTreeSet<&str> = plate
        .wells
        .iter()
        .map(|w| w.target.as_str())
        .filter(|t| !t.is_empty())
        .collect();
    v = v.child(bold(if plate.wells.is_empty() {
        "No wells read yet: the samples wait for your answers above.".to_string()
    } else {
        format!(
            "Read as {} wells: {} samples, {} {}",
            plate.wells.len(),
            samples.len(),
            targets.len(),
            if targets.len() == 1 {
                "target"
            } else {
                "targets"
            }
        )
    }));
    if !plate.wells.is_empty() {
        let mut first = table_box().max_w(px(560.0)).child(
            table_row(true, false)
                .child(cell(Some(150.0), bold("Well")))
                .child(cell(Some(160.0), bold("Sample")))
                .child(cell(Some(120.0), bold("Target")))
                .child(cell(Some(80.0), bold("Cq"))),
        );
        for (i, w) in plate.wells.iter().take(6).enumerate() {
            first = first.child(
                table_row(false, i % 2 == 1)
                    .child(cell(Some(150.0), cell_text(w.well.clone())))
                    .child(cell(Some(160.0), cell_text(w.sample.clone())))
                    .child(cell(Some(120.0), cell_text(w.target.clone())))
                    .child(cell(
                        Some(80.0),
                        cell_text(w.cq.map_or_else(|| "–".into(), hu)),
                    )),
            );
        }
        v = v
            .child(muted("Rows with the same sample are its wells, measured again. The first wells, as Sandhill reads them:"))
            .child(scrolling_table(first, 510.0));
    }
    let (confirm, aside) = (id.clone(), id);
    v.child(
        row()
            .gap(px(look::GAP_8))
            .child(button(
                "Confirm the Columns",
                Kind::Primary,
                !answer.confirmed && !page.g.sending,
                "qpcr-table-confirm",
                d.act(move |wb| wb.qpcr_table_confirm(confirm.clone())),
            ))
            .child(button(
                "Not a Plate",
                Kind::Plain,
                !page.g.sending,
                "qpcr-not-a-plate",
                d.act(move |wb| wb.qpcr_not_a_plate(aside.clone())),
            )),
    )
}

pub fn plates_body(page: &Page, d: &Do) -> View {
    let q = page.qpcr;
    let shown = q.plates.get(page.g.plate);
    let table = shown.is_some_and(|p| p.table.is_some());
    let head = column()
        .gap(px(look::GAP_8))
        .child(title("Your plates"))
        .child(prose(if table {
            TABLE_EXPLAINED
        } else {
            PLATES_EXPLAINED
        }))
        .child(muted(LINKED))
        .child(bold(summary_line(q)));
    let p = gp();
    let mut results = column().gap(px(look::GAP_8));
    if let Some(error) = &page.g.error {
        results = results.child(line(error.clone(), p.err).max_w(px(760.0)));
    }
    match swap_box(page, d) {
        Some(b) => results = results.child(b),
        None if swapped(q) > 0 => {
            results = results.child(
                row()
                    .gap(px(look::GAP_8))
                    .child(mark_line(
                        Mark::Ok,
                        format!(
                            "Sample and Target swapped on {}, with each plate’s target as typed.",
                            if swapped(q) == q.plates.len() && q.plates.len() > 1 {
                                format!("all {} plates", q.plates.len())
                            } else {
                                format!(
                                    "{} {}",
                                    swapped(q),
                                    if swapped(q) == 1 { "plate" } else { "plates" }
                                )
                            }
                        ),
                        false,
                    ))
                    .child(button(
                        "Undo the Swap",
                        Kind::Plain,
                        !page.g.sending,
                        "qpcr-undo-swap",
                        d.act(|wb| wb.qpcr_undo_swap()),
                    )),
            )
        }
        None => {}
    }
    results = results.child(files_table(page, d));
    for aside in &q.edits.set_aside {
        let id = aside.clone();
        results = results.child(
            row()
                .gap(px(look::GAP_8))
                .child(muted(format!(
                    "Set aside, not a plate: {}",
                    file_name(aside)
                )))
                .child(button(
                    "Bring Back",
                    Kind::Plain,
                    !page.g.sending,
                    "qpcr-bring-back",
                    d.act(move |wb| wb.qpcr_bring_back(id.clone())),
                )),
        );
    }
    results = results.child(plate_pills(page, d));
    if let Some(plate) = shown {
        match &plate.table {
            Some(table) => results = results.child(table_chooser(page, plate, table, d)),
            None => {
                results = results
                    .children(paste_box(page, d))
                    .child(plate_grid(page, plate, d));
                results = results.children(selection(page, plate, d));
            }
        }
    }
    results = results.children(changes(page, d));
    results = results.children(calibration_view(page, d));
    let mut notes = column()
        .gap(px(look::GAP_6))
        .child(notes_head(&q.plate_checks));
    notes = check_lines(notes, &q.plate_checks);
    for other in &q.other_targets {
        let (plate, wells) = (other.plate.clone(), other.wells.clone());
        notes = notes.child(button(
            "Select Them",
            Kind::Plain,
            true,
            "qpcr-select-them",
            d.act(move |wb| wb.qpcr_select_wells(plate.clone(), wells.clone())),
        ));
    }
    let thresholds: Vec<String> = q
        .plates
        .iter()
        .flat_map(|p| {
            p.thresholds
                .iter()
                .map(|(t, v)| format!("{t} {}", qpcr_half_up(*v, 3)))
        })
        .collect();
    let numbers = card("The machine’s own numbers", 300.0).child(muted(if thresholds.is_empty() {
        "Sandhill uses the Cq the machine worked out, and says so in the methods. It doesn’t fit the curves again.".to_string()
    } else {
        format!(
            "Sandhill uses the Cq the machine worked out, with each target’s threshold ({}), and says so in the methods. It doesn’t fit the curves again.",
            thresholds.join(", ")
        )
    }));
    notes = notes
        .child(numbers)
        .child(look_at_note("the plate should look the way you pipetted it: each target where you put it, the blanks where you put them, and no well that should be empty holding a number."));
    split(page.wide, head, results, notes)
}

/// Calibrating between plates (Q1161): each gene's later plate tied to
/// its first by the samples on both, with On and Off.
fn calibration_view(page: &Page, d: &Do) -> Option<View> {
    let q = page.qpcr;
    if q.calibration.is_empty() {
        return None;
    }
    let name = |id: &str| {
        q.plates
            .iter()
            .position(|p| p.id == id)
            .map_or_else(|| id.to_string(), |i| format!("plate {}", i + 1))
    };
    let on = !q.edits.no_calibration;
    let (calibrate, leave) = (
        d.act(|wb| wb.qpcr_calibrate(true)),
        d.act(|wb| wb.qpcr_calibrate(false)),
    );
    let mut shared: Vec<String> = Vec::new();
    for c in &q.calibration {
        for s in &c.shared {
            if !shared.contains(&s.sample) {
                shared.push(s.sample.clone());
            }
        }
    }
    let mut table = table_box()
        .w_full()
        .test_id("qpcr-calibrated")
        .max_w(px(1000.0))
        .child(
            table_row(true, false)
                .child(cell(Some(110.0), bold("Target")))
                .child(cell(None, bold("Shared sample")))
                .child(cell(Some(130.0), bold("Mean Cq, first")))
                .child(cell(Some(130.0), bold("Mean Cq, later")))
                .child(cell(Some(130.0), bold("Later − first"))),
        );
    for c in &q.calibration {
        for (i, s) in c.shared.iter().enumerate() {
            table = table.child(
                table_row(false, false)
                    .child(cell(
                        Some(110.0),
                        t(if i == 0 {
                            c.target.clone()
                        } else {
                            String::new()
                        }),
                    ))
                    .child(cell(None, t(s.sample.clone())))
                    .child(cell(Some(130.0), t(qpcr_half_up(s.against, 2))))
                    .child(cell(Some(130.0), t(qpcr_half_up(s.plate, 2))))
                    .child(cell(Some(130.0), t(format!("{:+.2}", s.plate - s.against)))),
            );
        }
        table = table.child(
            table_row(false, false)
                .child(cell(Some(110.0), t(String::new())))
                .child(cell(
                    None,
                    muted(format!(
                        "{} against {}: {} by",
                        upper(&name(&c.plate)),
                        name(&c.against),
                        if c.offset >= 0.0 { "later" } else { "earlier" }
                    )),
                ))
                .child(cell(Some(130.0), t(String::new())))
                .child(cell(Some(130.0), t(String::new())))
                .child(cell(Some(130.0), bold(qpcr_half_up(c.offset.abs(), 2)))),
        );
    }
    Some(
        column()
            .gap(px(look::GAP_6))
            .test_id("qpcr-calibration")
            .child(bold("Calibrating between plates"))
            .child(prose("A gene on more than one plate is compared across plates. Samples run on both show the plates’ own difference, which is taken off the later plate’s wells of that gene before anything is compared. The wells keep the Cq the machine wrote."))
            .child(
                row()
                    .gap(px(look::GAP_8))
                    .items_center()
                    .child(t("Calibrate between plates"))
                    .child(
                        row()
                            .gap(px(look::GAP_2))
                            .child(pill("On", on, move || calibrate()))
                            .child(pill("Off", !on, move || leave())),
                    )
                    .child(muted(format!(
                        "Shared samples, found by name on both plates: {}.",
                        shared.join(", ")
                    ))),
            )
            .child(scrolling_table(table, 700.0)),
    )
}

fn upper(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

pub fn plates_footer(page: &Page, d: &Do) -> View {
    let q = page.qpcr;
    let warnings = q
        .plate_checks
        .iter()
        .filter(|c| c.outcome == GuidedOutcome::Warning)
        .count();
    let can = q.waiting.is_empty() && !page.g.sending;
    let message = match (q.waiting.first(), warnings) {
        (Some(first), _) => first.clone(),
        (None, 0) => "The plates are read. Continue to the targets.".into(),
        (None, 1) => "1 warning: look at it, then continue.".into(),
        (None, n) => format!("{n} warnings: look at them, then continue."),
    };
    bar(
        if q.waiting.is_empty() && warnings == 0 {
            Mark::Ok
        } else {
            Mark::Warn
        },
        message,
        vec![
            button(
                "Read Again",
                Kind::Plain,
                !page.g.sending,
                "qpcr-read-again",
                d.act(|wb| wb.qpcr_read_again()),
            ),
            button(
                "Continue",
                Kind::Primary,
                can,
                "guided-continue",
                d.act(|wb| wb.qpcr_continue_plates()),
            ),
        ],
    )
}

// ---- Targets -------------------------------------------------------------

fn fit_line(fit: &sandhill_proto::QpcrStandardFit) -> String {
    let interval = match (fit.low, fit.high) {
        (Some(lo), Some(hi)) => format!(
            " (95%: {} to {}%)",
            qpcr_half_up(lo, 1),
            qpcr_half_up(hi, 1)
        ),
        _ => String::new(),
    };
    format!(
        "Standards: slope {}, efficiency {}%{interval}, R² {}, {} steps over {} logs, {} wells",
        qpcr_half_up(fit.slope, 2),
        qpcr_half_up(fit.efficiency, 1),
        qpcr_half_up(fit.r2, 3),
        fit.steps,
        qpcr_half_up(fit.logs, 1),
        fit.wells
    )
}

/// What a target is, as its row's buttons say it.
fn kind_word(kind: QpcrTargetKind) -> &'static str {
    match kind {
        QpcrTargetKind::Interest => "Gene of interest",
        QpcrTargetKind::Reference => "Reference gene",
        QpcrTargetKind::NotUsed => "Not used",
    }
}

/// A target's efficiency as a copy of the table says it: the button
/// picked, and what was typed.
fn efficiency_word(r: &super::TargetRow) -> SharedString {
    match r.efficiency {
        Efficiency::Assumed => "100%".into(),
        Efficiency::Standards => "From the standards".into(),
        Efficiency::Typed => format!("{}%", r.percent.get().trim()).into(),
    }
}

pub fn targets_body(page: &Page, d: &Do) -> View {
    let q = page.qpcr;
    let head = column()
        .gap(px(look::GAP_8))
        .child(title("Targets"))
        .child(prose(TARGETS_EXPLAINED));
    let mut results = column().gap(px(look::GAP_8));
    if let Some(error) = &page.g.error {
        results = results.child(line(error.clone(), gp().err).max_w(px(760.0)));
    }
    let mut table = table_box()
        .w_full()
        .test_id("qpcr-targets")
        .max_w(px(1000.0))
        .child(
            table_row(true, false)
                .child(cell(Some(110.0), bold("Target")))
                .child(cell(Some(320.0), bold("It is")))
                .child(cell(Some(130.0), bold("Measured in")))
                .child(cell(None, bold("Efficiency"))),
        );
    for (i, r) in page.g.targets.iter().enumerate() {
        let saved = q.targets.iter().find(|t| t.target == r.target);
        let mut kinds = row().gap(px(look::GAP_2));
        for kind in [
            QpcrTargetKind::Interest,
            QpcrTargetKind::Reference,
            QpcrTargetKind::NotUsed,
        ] {
            let act = d.act(move |wb| wb.qpcr_target_kind(i, kind));
            kinds = kinds.child(pill(kind_word(kind), r.kind == kind, move || act()));
        }
        let guessed = saved.is_some_and(|t| t.guessed);
        let has_fit = saved.and_then(|t| t.standards.as_ref()).is_some();
        let mut effs = row().gap(px(look::GAP_2));
        for (label, e, on) in [
            ("100%", Efficiency::Assumed, true),
            ("From the standards", Efficiency::Standards, has_fit),
            ("Typed in", Efficiency::Typed, true),
        ] {
            if !on {
                continue;
            }
            let act = d.act(move |wb| wb.qpcr_target_efficiency(i, e));
            effs = effs.child(pill(label, r.efficiency == e, move || act()));
        }
        let mut eff = column().gap(px(look::GAP_4)).child(effs);
        if r.efficiency == Efficiency::Typed {
            eff = eff.child(
                row()
                    .gap(px(look::GAP_4))
                    .child(
                        field(r.percent, "95")
                            .w(px(60.0))
                            .test_id(&format!("qpcr-percent-{i}")),
                    )
                    .child(t("%"))
                    .child(
                        field(r.source, "Where it comes from")
                            .w(px(220.0))
                            .test_id(&format!("qpcr-source-{i}")),
                    ),
            );
        }
        if let Some(fit) = saved.and_then(|t| t.standards.as_ref()) {
            eff = eff.child(muted(fit_line(fit)));
        }
        let taller = r.efficiency == Efficiency::Typed || has_fit;
        let measured = saved.map_or_else(String::new, |t| {
            format!("{} wells, {} samples", t.wells, t.samples)
        });
        table = table.child(
            table_row(false, i % 2 == 1)
                .h(move || px(look::row() * if taller { 2.4 } else { 1.25 }))
                .child(cell(Some(110.0), bold(r.target.clone())))
                .child(cell(
                    Some(320.0),
                    row()
                        .gap(px(look::GAP_4))
                        .child(kinds.select_none())
                        .child(copied(kind_word(r.kind)))
                        .children(guessed.then(guess_tag)),
                ))
                .child(cell(Some(130.0), cell_text(measured)))
                .child(cell(None, eff.select_none()).child(copied(efficiency_word(r)))),
        );
    }
    results = results.child(scrolling_table(table, 860.0));
    let assumed: Vec<&str> = page
        .g
        .targets
        .iter()
        .filter(|r| r.kind != QpcrTargetKind::NotUsed && r.efficiency == Efficiency::Assumed)
        .map(|r| r.target.as_str())
        .collect();
    let references = page
        .g
        .targets
        .iter()
        .filter(|r| r.kind == QpcrTargetKind::Reference)
        .count();
    let mut checks = Vec::new();
    if !assumed.is_empty() {
        checks.push(GuidedCheck {
            outcome: GuidedOutcome::Warning,
            text: format!(
                "{} {} taken as 100% efficient: nothing measured it. MIQE 2.0 says assuming 100% brings a bias that grows with the Cq; the warning stays on the results and in the report.",
                assumed.join(", "),
                if assumed.len() == 1 { "is" } else { "are" }
            ),
        });
    }
    match references {
        0 => checks.push(GuidedCheck {
            outcome: GuidedOutcome::Warning,
            text: "No reference gene yet: choose at least one.".into(),
        }),
        1 => checks.push(GuidedCheck {
            outcome: GuidedOutcome::Warning,
            text: "Only one reference gene: nothing can check it against another. Sandhill goes on, with a warning carried into the results and the report.".into(),
        }),
        n => checks.push(GuidedCheck {
            outcome: GuidedOutcome::Pass,
            text: format!("{n} reference genes: the next steps check them against each other."),
        }),
    }
    for t_ in &q.targets {
        if let Some(fit) = &t_.standards {
            let mut notes = Vec::new();
            if fit.r2 < 0.99 {
                notes.push(format!("R² {} is under 0.99", qpcr_half_up(fit.r2, 3)));
            }
            if fit.logs < 5.0 {
                notes.push(format!(
                    "the standards span {} logs, fewer than 5",
                    qpcr_half_up(fit.logs, 1)
                ));
            }
            if !(90.0..=110.0).contains(&fit.efficiency) {
                notes.push(format!(
                    "{}% is outside 90 to 110%",
                    qpcr_half_up(fit.efficiency, 1)
                ));
            }
            if !notes.is_empty() {
                checks.push(GuidedCheck {
                    outcome: GuidedOutcome::Warning,
                    text: format!("{}’s standards: {}.", t_.target, notes.join("; ")),
                });
            }
        }
    }
    checks.sort_by_key(|c| c.outcome != GuidedOutcome::Warning);
    let mut notes = column().gap(px(look::GAP_6)).child(notes_head(&checks));
    notes = check_lines(notes, &checks).child(look_at_note(
        "each gene of interest should be one you asked about, and each reference gene one you chose to stand for how much RNA went in. Guess marks what was read from a name.",
    ));
    split(page.wide, head, results, notes)
}

pub fn targets_footer(page: &Page, d: &Do) -> View {
    let interest = page
        .g
        .targets
        .iter()
        .any(|r| r.kind == QpcrTargetKind::Interest);
    plain_bar(
        if interest {
            "Save the targets to continue.".into()
        } else {
            "Choose at least one gene of interest.".into()
        },
        vec![button(
            "Save Targets",
            Kind::Primary,
            interest && !page.g.sending,
            "guided-continue",
            d.act(|wb| wb.qpcr_save_targets()),
        )],
    )
}

// ---- Your samples ----------------------------------------------------------

pub fn samples_body(page: &Page, d: &Do) -> View {
    let q = page.qpcr;
    let head = column()
        .gap(px(look::GAP_8))
        .child(title("Your samples"))
        .child(prose(SAMPLES_EXPLAINED));
    let mut results = column().gap(px(look::GAP_8));
    if let Some(error) = &page.g.error {
        results = results.child(line(error.clone(), gp().err).max_w(px(760.0)));
    }
    let mut units = row().gap(px(look::GAP_2));
    for (label, unit) in [
        (
            "An independent experiment",
            ImageSampleUnit::IndependentExperiment,
        ),
        ("An animal", ImageSampleUnit::Animal),
        ("A person", ImageSampleUnit::Person),
    ] {
        let act = d.act(move |wb| wb.qpcr_unit(unit));
        units = units.child(pill(label, page.g.unit == Some(unit), move || act()));
    }
    results = results.child(
        row()
            .gap(px(look::GAP_8))
            .child(t("One sample is"))
            .child(units),
    );
    let mut table = table_box()
        .w_full()
        .test_id("qpcr-samples")
        .max_w(px(900.0))
        .child(
            table_row(true, false)
                .child(cell(Some(60.0), bold("Keep")))
                .child(cell(Some(180.0), bold("Sample")))
                .child(cell(Some(140.0), bold("Wells")))
                .child(cell(Some(180.0), bold("Group")))
                .child(cell(None, bold("Experiment"))),
        );
    for (i, r) in page.g.samples.iter().enumerate() {
        let saved = q.samples.rows.iter().find(|s| s.sample == r.sample);
        let wells = saved.map_or_else(String::new, |s| {
            format!("{}, {} with a Cq", s.fields, s.usable_fields)
        });
        let keep = d.act(move |wb| {
            wb.qpcr_keep(
                i,
                !wb.guide
                    .qpcr
                    .with_untracked(|g| g.samples.get(i).is_some_and(|r| r.keep)),
            )
        });
        table = table.child(
            table_row(false, i % 2 == 1)
                .child(
                    cell(
                        Some(60.0),
                        tick(
                            Some(r.keep),
                            true,
                            &format!("Keep {}", r.sample),
                            move |_| keep(),
                        ),
                    )
                    .child(yes_no(r.keep)),
                )
                .child(cell(Some(180.0), cell_text(r.sample.clone())))
                .child(cell(Some(140.0), cell_text(wells)))
                .child(
                    cell(
                        Some(180.0),
                        field(r.group, "Its group")
                            .w(px(160.0))
                            .test_id(&format!("qpcr-group-{i}")),
                    )
                    .child(typed(r.group)),
                )
                .child(
                    cell(
                        None,
                        field(r.experiment, "Optional")
                            .w(px(160.0))
                            .test_id(&format!("qpcr-experiment-{i}")),
                    )
                    .child(typed(r.experiment)),
                ),
        );
    }
    results = results.child(scrolling_table(table, 730.0));
    let checks: Vec<GuidedCheck> = q
        .samples
        .checks
        .iter()
        .map(|text| GuidedCheck {
            outcome: GuidedOutcome::Warning,
            text: text.clone(),
        })
        .collect();
    let mut notes = column().gap(px(look::GAP_6)).child(notes_head(&checks));
    notes = check_lines(notes, &checks)
        .child(card("Groups from the names", 300.0).child(muted(
            "Each group was guessed from a sample’s name (Veh_1 is Veh). An experiment, when given, pairs the samples grown on the same day.",
        )))
        .child(look_at_note("each sample should be one culture, animal or person, and each group the treatment you gave it."));
    split(page.wide, head, results, notes)
}

pub fn samples_footer(page: &Page, d: &Do) -> View {
    let ready = page.g.unit.is_some();
    plain_bar(
        if ready {
            "Save the samples to continue.".into()
        } else {
            "Say what one sample is to continue.".into()
        },
        vec![button(
            "Save the Samples",
            Kind::Primary,
            ready && !page.g.sending,
            "guided-continue",
            d.act(|wb| wb.qpcr_save_samples()),
        )],
    )
}

// ---- Replicates and blanks ---------------------------------------------------

fn plate_label(q: &GuidedQpcr, id: &str) -> String {
    q.plates
        .iter()
        .position(|p| p.id == id)
        .map_or_else(|| id.to_string(), |i| format!("Plate {}", i + 1))
}

/// Why a finding is listed, in the table's column.
pub fn why(f: &QpcrFinding) -> String {
    match f.kind {
        QpcrFindingKind::FarFromAll => format!(
            "{} cycles or more from {}",
            qpcr_half_up(f.value.unwrap_or_default(), 1),
            if f.beside.len() == 2 {
                "both"
            } else {
                "all the others"
            }
        ),
        QpcrFindingKind::OddOneOut => format!(
            "{} cycles from its two partners",
            qpcr_half_up(f.value.unwrap_or_default(), 1)
        ),
        QpcrFindingKind::TwoDisagree => format!(
            "{} cycles apart: can’t tell which is right",
            hu(f.value.unwrap_or_default())
        ),
        QpcrFindingKind::Spread => {
            format!("spread {} cycles (SD)", hu(f.value.unwrap_or_default()))
        }
        QpcrFindingKind::Late => "later than cycle 35".into(),
        QpcrFindingKind::NoCq => "no Cq".into(),
        QpcrFindingKind::NotDetected => "not detected".into(),
        QpcrFindingKind::BlankNear => format!(
            "only {} cycles after the samples",
            qpcr_half_up(f.value.unwrap_or_default(), 1)
        ),
        QpcrFindingKind::BlankLate => format!(
            "{} cycles after the samples",
            qpcr_half_up(f.value.unwrap_or_default(), 1)
        ),
        QpcrFindingKind::MeltPeaks => "two melt peaks".into(),
        QpcrFindingKind::MeltOff => "melts apart from its target".into(),
        QpcrFindingKind::MachineFlag => "the machine’s flag".into(),
    }
}

pub fn wells_body(page: &Page, d: &Do) -> View {
    let q = page.qpcr;
    let head = column()
        .gap(px(look::GAP_8))
        .child(title("Replicates and blanks"))
        .child(prose(WELLS_EXPLAINED));
    let p = gp();
    let mut results = column().gap(px(look::GAP_8));
    if let Some(error) = &page.g.error {
        results = results.child(line(error.clone(), p.err).max_w(px(760.0)));
    }
    let Some(checks) = &q.checks else {
        return split(
            page.wide,
            head,
            results.child(muted("Save Your samples first.")),
            column(),
        );
    };
    let suggested = checks.findings.iter().filter(|f| f.suggest).count();
    let melt2 = checks
        .findings
        .iter()
        .filter(|f| f.kind == QpcrFindingKind::MeltPeaks)
        .count();
    results = results
        .child(t(format!(
            "{} sample wells and {} blanks; {} of the blanks with a Cq; {} {} far from {}.",
            checks.sample_wells,
            checks.blanks,
            checks.blanks_with_cq,
            suggested,
            if suggested == 1 { "well" } else { "wells" },
            if suggested == 1 {
                "its partners"
            } else {
                "their partners"
            },
        )))
        .child(
            row()
                .gap(px(look::GAP_6))
                .child(tile(
                    checks.median_spread.map_or_else(|| "–".into(), hu),
                    "Median spread of a sample’s wells",
                    None,
                ))
                .child(tile(
                    suggested.to_string(),
                    "Wells far from their partners",
                    (suggested > 0).then_some(p.warn),
                ))
                .child(tile(
                    format!("{} of {}", checks.blanks_with_cq, checks.blanks),
                    "Blanks with a Cq",
                    (checks.blanks_with_cq > 0).then_some(p.warn),
                ))
                .child(tile(
                    melt2.to_string(),
                    "Wells with two melt peaks",
                    (melt2 > 0).then_some(p.warn),
                )),
        )
        .child(spread_figure(q));
    // The wells that need a look, each with Leave out (Q1029).
    let listed: Vec<&QpcrFinding> = checks
        .findings
        .iter()
        .filter(|f| {
            !matches!(
                f.kind,
                QpcrFindingKind::MachineFlag | QpcrFindingKind::NotDetected
            )
        })
        .collect();
    let mut table = table_box()
        .w_full()
        .test_id("qpcr-findings")
        .max_w(px(1100.0))
        .child(
            table_row(true, false)
                .child(cell(Some(64.0), bold("Plate")))
                .child(cell(Some(56.0), bold("Well")))
                .child(cell(Some(90.0), bold("Holds")))
                .child(cell(Some(80.0), bold("Target")))
                .child(cell(Some(60.0), bold("Cq")))
                .child(cell(Some(190.0), bold("Beside it")))
                .child(cell(None, bold("Why it is listed")))
                .child(cell(Some(230.0), bold("In the results"))),
        );
    for (i, f) in listed.iter().enumerate() {
        let well = f.wells.first().cloned().unwrap_or_default();
        let left = q
            .left_out
            .iter()
            .find(|l| l.plate == f.plate && l.well == well);
        let beside = match f.kind {
            QpcrFindingKind::BlankNear | QpcrFindingKind::BlankLate => f
                .beside
                .first()
                .map(|v| format!("the latest sample: {}", hu(*v)))
                .unwrap_or_default(),
            _ if f.beside.is_empty() => String::new(),
            _ => format!(
                "its partners: {}",
                f.beside
                    .iter()
                    .map(|v| hu(*v))
                    .collect::<Vec<_>>()
                    .join(" and ")
            ),
        };
        let results_cell: View = if about_a_blank(f.kind) {
            view().child(muted("Not a sample"))
        } else if let Some(l) = left {
            let (plate, w) = (l.plate.clone(), l.well.clone());
            row()
                .gap(px(look::GAP_4))
                .child(t(format!("Left out: {}", l.reason)).number_of_lines(1))
                .child(
                    button(
                        "Bring Back",
                        Kind::Plain,
                        !page.g.sending,
                        &format!("qpcr-restore-{i}"),
                        d.act(move |wb| wb.qpcr_restore(plate.clone(), w.clone())),
                    )
                    .select_none(),
                )
        } else if f.suggest
            || matches!(
                f.kind,
                QpcrFindingKind::TwoDisagree
                    | QpcrFindingKind::Spread
                    | QpcrFindingKind::Late
                    | QpcrFindingKind::MeltPeaks
                    | QpcrFindingKind::MeltOff
            )
        {
            let (plate, w, reason) = (f.plate.clone(), well.clone(), leave_reason(f));
            let ask =
                d.act(move |wb| wb.qpcr_leave_out_ask(plate.clone(), w.clone(), reason.clone()));
            row()
                .gap(px(look::GAP_4))
                .child(tick(
                    Some(false),
                    !page.g.sending,
                    &format!("Leave out {well}"),
                    move |_| ask(),
                ))
                .child(t("Leave out").select_none())
                .child(copied("Counted"))
                .children(f.suggest.then(|| {
                    view()
                        .px(px(look::GAP_4))
                        .rounded(px(look::CONTROL_RADIUS))
                        .bg(p.ink(look::ROW_HOVER))
                        .child(
                            text("Suggested")
                                .select_none()
                                .text_size(move || px(look::caption()))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.muted),
                        )
                }))
        } else {
            view().child(muted("Counted"))
        };
        // Leave Out a Well…: asked in the well's own row, which keeps its
        // height, with its reason (UI rules). The question and its reason
        // are by the buttons, where a table scrolled to its last column
        // shows them.
        if let Some((_, _, reason)) = page
            .g
            .leave_out
            .as_ref()
            .filter(|(plate, w, _)| *plate == f.plate && *w == well)
        {
            let cancel = d.act(|wb| wb.qpcr_leave_out_cancel());
            look::on_escape({
                let cancel = cancel.clone();
                move || cancel()
            });
            let leave = d.act(|wb| wb.qpcr_leave_out());
            let submit = leave.clone();
            table = table.child(
                table_row(false, i % 2 == 1)
                    .gap(px(look::GAP_8))
                    .test_id("qpcr-leave-out")
                    .child(muted(
                        "It stays in wells.tsv with your reason; the report lists it.",
                    ))
                    .child(view().flex_1())
                    .child(bold(format!("Leave out {well}?")).test_id("qpcr-leave-out-question"))
                    .child(
                        field(*reason, "Why")
                            .w(px(200.0))
                            .test_id("qpcr-leave-out-reason")
                            .on_submit(move |_: &str| submit()),
                    )
                    .child(button(
                        "Cancel",
                        Kind::Plain,
                        true,
                        "qpcr-leave-out-cancel",
                        cancel,
                    ))
                    .child(button(
                        "Leave Out",
                        Kind::Danger,
                        !page.g.sending,
                        "qpcr-leave-out-confirm",
                        leave,
                    )),
            );
            continue;
        }
        table = table.child(
            table_row(false, i % 2 == 1)
                .child(cell(Some(64.0), cell_text(plate_label(q, &f.plate))))
                .child(cell(Some(56.0), cell_text(f.wells.join(", "))))
                .child(cell(Some(90.0), cell_text(f.sample.clone())))
                .child(cell(Some(80.0), cell_text(f.target.clone())))
                .child(cell(
                    Some(60.0),
                    cell_text(f.cq.map_or_else(|| "–".into(), hu)),
                ))
                .child(cell(Some(190.0), cell_text(beside)))
                .child(cell(None, cell_text(why(f))))
                .child(cell(Some(230.0), results_cell)),
        );
    }
    if !listed.is_empty() {
        results = results.child(scrolling_table(table, 1000.0));
    }
    let mut notes = column()
        .gap(px(look::GAP_6))
        .child(notes_head(&checks.checks));
    notes = check_lines(notes, &checks.checks).child(look_at_note(
        "one well far from its two partners is usually a slip, and so is one more than 3 cycles from both, even when the other two disagree; leaving it out won’t mend those two. A blank that comes up within 5 cycles of the samples means the target’s wells can’t be trusted.",
    ));
    split(page.wide, head, results, notes)
}

/// A finding about a blank, not a sample.
fn about_a_blank(kind: QpcrFindingKind) -> bool {
    matches!(
        kind,
        QpcrFindingKind::BlankNear | QpcrFindingKind::BlankLate
    )
}

/// The reason offered when a listed well is ticked.
pub fn leave_reason(f: &QpcrFinding) -> String {
    match f.kind {
        QpcrFindingKind::FarFromAll => "More than 3 cycles from both of its partners.".into(),
        QpcrFindingKind::OddOneOut => "Far from its two partners, which agree.".into(),
        QpcrFindingKind::MeltPeaks | QpcrFindingKind::MeltOff => {
            "Its melt shows another product.".into()
        }
        QpcrFindingKind::Late => "Later than cycle 35.".into(),
        _ => String::new(),
    }
}

/// How well each sample's wells agree: one column of dots for each
/// target, the dashed line at 0.3 (drawing `replicates`); a spread above
/// the top sits on it, with its value.
fn spread_figure(q: &GuidedQpcr) -> View {
    let p = gp();
    let Some(checks) = &q.checks else {
        return view();
    };
    let mut targets: Vec<&str> = Vec::new();
    for s in &checks.spreads {
        if !targets.contains(&s.target.as_str()) {
            targets.push(&s.target);
        }
    }
    if targets.is_empty() {
        return view();
    }
    let (w, h, top) = (420.0f32, 180.0f32, 0.8f64);
    let col = w / targets.len() as f32;
    let y = |v: f64| h - (v.min(top) / top) as f32 * h;
    let mut plot = view()
        .w(px(w))
        .h(px(h))
        .relative()
        .border_l(px(1.0))
        .border_b(px(1.0))
        .border_color(p.line)
        .child(
            view()
                .absolute()
                .left(px(0.0))
                .top(px(y(SPREAD_MARK)))
                .w(px(w))
                .h(px(1.0))
                .bg(p.ink(30.0)),
        );
    for (ti, target) in targets.iter().enumerate() {
        let spreads: Vec<_> = checks
            .spreads
            .iter()
            .filter(|s| s.target == *target)
            .collect();
        for (k, s) in spreads.iter().enumerate() {
            let x = col * ti as f32 + col * (0.2 + 0.6 * (k as f32 + 0.5) / spreads.len() as f32);
            let high = s.sd > SPREAD_MARK;
            let dot = view()
                .absolute()
                .left(px(x - 3.5))
                .top(px(y(s.sd) - 3.5))
                .size(px(7.0))
                .rounded_full()
                .bg(move || if high { p.warn } else { look::accent_mark() })
                .tooltip(look::tip(&format!(
                    "{} · {}: {} (SD)",
                    s.sample,
                    s.target,
                    hu(s.sd)
                )));
            plot = plot.child(dot);
        }
    }
    let mut labels = view().flex_row().w(px(w));
    for target in &targets {
        labels = labels.child(
            view()
                .w(px(col))
                .items_center()
                .child(t(target.to_string()).text_color(p.muted)),
        );
    }
    column()
        .gap(px(look::GAP_4))
        .test_id("qpcr-spread")
        .child(bold("How well each sample’s wells agree"))
        .child(plot)
        .child(labels)
        .child(muted("Each dot is a sample’s wells of one target: their spread (SD, cycles), from 0 at the bottom to 0.8 at the top; the line is 0.3."))
}

/// The spread above which a sample's wells are listed (a setting).
pub const SPREAD_MARK: f64 = 0.3;

pub fn wells_footer(page: &Page, d: &Do) -> View {
    let warnings = page.qpcr.checks.as_ref().map_or(0, |c| {
        c.checks
            .iter()
            .filter(|x| x.outcome == GuidedOutcome::Warning)
            .count()
    });
    bar(
        if warnings == 0 { Mark::Ok } else { Mark::Warn },
        match warnings {
            0 => "Every well agrees and the blanks are clean.".into(),
            1 => "1 warning: look at it, then continue.".into(),
            n => format!("{n} warnings: look at them, then continue."),
        },
        vec![button(
            "Continue",
            Kind::Primary,
            page.qpcr.checks.is_some() && !page.g.sending,
            "guided-continue",
            d.act(|wb| wb.qpcr_continue_wells()),
        )],
    )
}

/// Your plates in the step list: "6 plates, 183 wells, from a Bio-Rad CFX".
pub fn summary_rail(q: &GuidedQpcr) -> String {
    summary_line(q).replace(" wells in use,", " wells,")
}
