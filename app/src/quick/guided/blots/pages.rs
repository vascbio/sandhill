//! Your blots and Your samples (drawn in `docs/design/ui/western-qpcr/`
//! as `blots`; Your samples as RT-qPCR's), made from plain values so they
//! draw without a window. Every line the device worked out comes from the
//! record.

use std::collections::BTreeSet;

use nsh_core::prelude::*;
use sandhill_proto::{
    BLOT_DISPLAY_WARNING, BlotPicture, BlotRole, GuidedBlots, GuidedCheck, GuidedOutcome,
    ImageSampleUnit,
};

use super::{BlotsGuide, thousands};
use crate::look;
use crate::quick::guided::copying::{typed, yes_no};
use crate::quick::guided::images::view::{
    Act, Do, Mark, bar, card, cell, cell_text, dropdown, mark_line, muted, plain_bar, split,
};
use crate::quick::guided::reads::view::{scrolling_table, table_box, table_row, tick, title};
use crate::quick::guided::view::{bold, column, look_at_note, prose, row, t};
use crate::quick::single_cell::python::download::decimal_size;
use crate::quick::view::{field, gp, line, pill, small_button};
use crate::welcome::widgets::Kind;

/// What a page is drawn from.
pub struct Page<'a> {
    pub blots: &'a GuidedBlots,
    pub g: &'a BlotsGuide,
    /// The notes beside the results (a wide step), else under them.
    pub wide: bool,
    /// "This Mac" or the server's name.
    pub device: String,
}

pub const LINKED: &str = "Your files stay where they are: data/ links to them. Moving or deleting them stops this analysis.";
pub const SAMPLES_EXPLAINED: &str = "Say what one sample is and which group each belongs to. A sample is what the tests count: cells grown and treated on another day, an animal or a person, never a lane.";
pub const ROLES: [BlotRole; 5] = [
    BlotRole::Interest,
    BlotRole::LoadingProtein,
    BlotRole::LoadingTotal,
    BlotRole::Marker,
    BlotRole::NotUsed,
];

pub(super) fn button(label: &str, kind: Kind, on: bool, id: &str, act: Act) -> View {
    small_button(label, kind, on, move || act()).test_id(id)
}

pub(super) fn guess_tag() -> View {
    let p = gp();
    view()
        .px(px(look::GAP_4))
        .rounded(px(look::CONTROL_RADIUS))
        .bg(p.ink(look::ROW_HOVER))
        .flex_none()
        .test_id("blots-guess")
        .child(
            text("Guess")
                .select_none()
                .text_size(move || px(look::caption()))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.muted),
        )
}

pub(super) fn warnings(checks: &[GuidedCheck]) -> usize {
    checks
        .iter()
        .filter(|c| c.outcome == GuidedOutcome::Warning)
        .count()
}

pub(super) fn notes_head(checks: &[GuidedCheck]) -> View {
    view().child(bold(match warnings(checks) {
        0 => "No warnings".to_string(),
        1 => "1 warning".to_string(),
        n => format!("{n} warnings"),
    }))
}

pub(super) fn check_lines(mut notes: View, checks: &[GuidedCheck]) -> View {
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

/// The footer's line for a step's warnings.
pub(super) fn warning_line(n: usize, clear: &str) -> (Mark, String) {
    match n {
        0 => (Mark::Ok, clear.to_string()),
        1 => (Mark::Warn, "1 warning: look at it, then continue.".into()),
        n => (
            Mark::Warn,
            format!("{n} warnings: look at them, then continue."),
        ),
    }
}

pub fn file_name(file: &str) -> &str {
    file.rsplit('/').next().unwrap_or(file)
}

/// What a picture shows, for headings and pills: its protein, else its
/// file's name.
pub fn shows(p: &BlotPicture) -> String {
    p.protein
        .clone()
        .unwrap_or_else(|| file_name(&p.file).to_string())
}

/// Whether a picture's numbers are measured (the daemon's rule).
pub fn measured(blots: &GuidedBlots, p: &BlotPicture) -> bool {
    matches!(
        p.role,
        BlotRole::Interest | BlotRole::LoadingProtein | BlotRole::LoadingTotal
    ) && (p.display_copy.is_none() || blots.edits.only_picture)
}

fn depth(p: &BlotPicture) -> String {
    if p.float {
        "floating point".into()
    } else if p.colour == "colour" {
        format!("{}-bit, colour", p.stored_bits)
    } else {
        format!("{}-bit", p.stored_bits)
    }
}

/// "1 membrane, 4 pictures", for the header and the step's line.
pub fn summary_rail(blots: &GuidedBlots) -> String {
    let used: Vec<&BlotPicture> = blots
        .pictures
        .iter()
        .filter(|p| measured(blots, p))
        .collect();
    let membranes: BTreeSet<u32> = used.iter().map(|p| p.membrane).collect();
    if blots.pictures.is_empty() {
        let n = blots.sources.len();
        return format!("{n} {}", if n == 1 { "picture" } else { "pictures" });
    }
    format!(
        "{} {}, {} {}",
        membranes.len(),
        if membranes.len() == 1 {
            "membrane"
        } else {
            "membranes"
        },
        used.len(),
        if used.len() == 1 {
            "picture"
        } else {
            "pictures"
        }
    )
}

/// "4 pictures of 1 membrane", then each bit depth.
fn picture_words(blots: &GuidedBlots) -> Vec<String> {
    let used: Vec<&BlotPicture> = blots
        .pictures
        .iter()
        .filter(|p| measured(blots, p))
        .collect();
    let membranes: BTreeSet<u32> = used.iter().map(|p| p.membrane).collect();
    let depths: BTreeSet<String> = used.iter().map(|p| depth(p)).collect();
    let mut words = vec![format!(
        "{} {} of {} {}",
        used.len(),
        if used.len() == 1 {
            "picture"
        } else {
            "pictures"
        },
        membranes.len(),
        if membranes.len() == 1 {
            "membrane"
        } else {
            "membranes"
        }
    )];
    words.extend(depths);
    words
}

/// "4 pictures of 1 membrane, 16-bit", Your blots' line in the step list.
pub fn step_line(blots: &GuidedBlots) -> String {
    picture_words(blots).join(", ")
}

/// "4 pictures of 1 membrane, 16-bit, 12.4 MB, in /Volumes/Lab/Blots".
pub fn summary_line(blots: &GuidedBlots) -> String {
    let bytes: u64 = blots.sources.iter().map(|s| s.bytes).sum();
    let folder = blots
        .sources
        .first()
        .map(|s| {
            s.source
                .strip_suffix(&s.relative)
                .unwrap_or(&s.source)
                .trim_end_matches('/')
                .to_string()
        })
        .unwrap_or_default();
    let mut words = picture_words(blots);
    words.push(decimal_size(bytes));
    format!("{}, in {folder}", words.join(", "))
}

fn explained(blots: &GuidedBlots) -> String {
    let originals: Vec<&BlotPicture> = blots
        .pictures
        .iter()
        .filter(|p| p.display_copy.is_none())
        .collect();
    let sixteen =
        !originals.is_empty() && originals.iter().all(|p| p.stored_bits == 16 && !p.float);
    format!(
        "Check that Sandhill read each picture as the imager saved it, and say what each one shows. The numbers come from the imager’s own {}pictures, never from a picture saved for a figure.",
        if sixteen { "16-bit " } else { "" }
    )
}

// ---- Your blots ------------------------------------------------------------

fn brightest(p: &BlotPicture) -> View {
    let pal = gp();
    if p.saturated > 0 {
        let top = p.top.unwrap_or(p.brightest);
        let words = format!(
            "{} · {} {}",
            thousands(top as i64),
            thousands(p.saturated as i64),
            if p.saturated == 1 { "pixel" } else { "pixels" }
        );
        view().child(line(words, pal.warn).w_full().text_right())
    } else {
        view().child(
            t(thousands(p.brightest.round() as i64))
                .w_full()
                .text_right(),
        )
    }
}

const PICTURE: f32 = 140.0;
const SHOWS: f32 = 160.0;
const IT_IS: f32 = 214.0;
const MEMBRANE: f32 = 74.0;
const PIXELS: f32 = 100.0;
const DEPTH: f32 = 70.0;
const TABLE: f32 = PICTURE + SHOWS + IT_IS + MEMBRANE + PIXELS + DEPTH + 150.0;

fn pictures_table(page: &Page, d: &Do) -> View {
    let b = page.blots;
    let membranes = b.pictures.iter().map(|p| p.membrane).max().unwrap_or(1);
    let mut table = table_box().w_full().child(
        table_row(true, false)
            .child(cell(Some(PICTURE), bold("Picture")))
            .child(cell(Some(SHOWS), bold("Shows")))
            .child(cell(Some(IT_IS), bold("It is")))
            .child(cell(Some(MEMBRANE), bold("Membrane")))
            .child(cell(Some(PIXELS), bold("Pixels").w_full().text_right()))
            .child(cell(Some(DEPTH), bold("Depth").pl(px(look::GAP_12))))
            .child(cell(None, bold("Brightest pixel").w_full().text_right())),
    );
    for (i, p) in b.pictures.iter().enumerate() {
        let id = p.id.clone();
        let roles: Vec<(String, bool, Act)> = ROLES
            .iter()
            .map(|&role| {
                let id = id.clone();
                (
                    role.label().to_string(),
                    p.role == role,
                    d.act(move |wb| wb.blots_role(id.clone(), role)),
                )
            })
            .collect();
        let homes: Vec<(String, bool, Act)> = (1..=membranes + 1)
            .map(|m| {
                let id = id.clone();
                (
                    m.to_string(),
                    p.membrane == m,
                    d.act(move |wb| wb.blots_picture_membrane(id.clone(), m)),
                )
            })
            .collect();
        let mut shows_cell = row().gap(px(look::GAP_4)).items_center();
        shows_cell = match page.g.protein(&p.id) {
            Some(name) => shows_cell
                .child(
                    field(name, "What it shows")
                        .w(px(SHOWS - 64.0))
                        .test_id(&format!("blots-shows-{i}")),
                )
                .child(typed(name)),
            None => shows_cell.child(cell_text(p.protein.clone().unwrap_or_default())),
        };
        if p.guessed && p.protein.is_some() {
            shows_cell = shows_cell.child(guess_tag());
        }
        table = table.child(
            table_row(false, i % 2 == 1)
                .child(cell(
                    Some(PICTURE),
                    cell_text(file_name(&p.file).to_string()),
                ))
                .child(cell(Some(SHOWS), shows_cell))
                .child(cell(
                    Some(IT_IS),
                    dropdown(
                        p.role.label(),
                        IT_IS - look::GAP_12,
                        &format!("blots-role-{i}"),
                        roles,
                    ),
                ))
                .child(cell(
                    Some(MEMBRANE),
                    dropdown(
                        &p.membrane.to_string(),
                        56.0,
                        &format!("blots-membrane-{i}"),
                        homes,
                    ),
                ))
                .child(cell(
                    Some(PIXELS),
                    t(format!(
                        "{} × {}",
                        thousands(i64::from(p.width)),
                        thousands(i64::from(p.height))
                    ))
                    .w_full()
                    .text_right(),
                ))
                .child(cell(Some(DEPTH), t(depth(p)).pl(px(look::GAP_12))))
                .child(cell(None, brightest(p))),
        );
    }
    if !b.aside.is_empty() {
        let figure = b.aside.iter().all(|a| a.display_copy);
        table = table.child(
            table_row(true, false)
                .child(cell(Some(PICTURE), bold("Set aside")))
                .child(cell(
                    None,
                    cell_text(if figure {
                        "Saved for a figure: the brightness was changed when it was saved, so it can’t be measured.".to_string()
                    } else {
                        "Not measured: each with why.".to_string()
                    }),
                )),
        );
        for (i, a) in b.aside.iter().enumerate() {
            let why = if figure {
                a.reason
                    .split_once('(')
                    .and_then(|(_, rest)| rest.split_once(')'))
                    .map_or_else(|| a.reason.clone(), |(inside, _)| inside.to_string())
            } else {
                a.reason.clone()
            };
            table = table.child(
                table_row(false, i % 2 == 1)
                    .child(cell(
                        Some(PICTURE),
                        line(file_name(&a.file).to_string(), gp().muted).number_of_lines(1),
                    ))
                    .child(cell(None, line(why, gp().muted).number_of_lines(1))),
            );
        }
    }
    scrolling_table(table, TABLE)
}

fn thumbnails(page: &Page) -> View {
    let mut grid = row().gap(px(look::GAP_12)).items_start();
    for p in page
        .blots
        .pictures
        .iter()
        .filter(|p| p.role != BlotRole::NotUsed)
    {
        let file = if page.g.as_saved {
            p.display_saved.as_ref()
        } else {
            p.display.as_ref()
        };
        let url = file.and_then(|f| page.g.shown.get(f).cloned().flatten());
        grid = grid.child(
            column()
                .w(px(240.0))
                .items_center()
                .gap(px(look::GAP_4))
                .child(crate::quick::guided::view::thumbnail_box(url, "Loading…"))
                .child(t(shows(p)).text_center()),
        );
    }
    grid
}

fn show_bands(page: &Page, d: &Do) -> View {
    let (dark, saved) = (
        d.act(|wb| wb.blots_as_saved(false)),
        d.act(|wb| wb.blots_as_saved(true)),
    );
    row()
        .gap(px(look::GAP_8))
        .items_center()
        .child(t("Show the bands"))
        .child(
            row()
                .gap(px(look::GAP_2))
                .child(pill("Dark on light", !page.g.as_saved, move || dark()))
                .child(pill(
                    "As the imager saved them",
                    page.g.as_saved,
                    move || saved(),
                )),
        )
        .child(muted("For looking only: it never changes the numbers."))
}

fn only_picture(page: &Page, d: &Do) -> Option<View> {
    let b = page.blots;
    if !b.pictures.iter().any(|p| p.display_copy.is_some()) {
        return None;
    }
    let on = b.edits.only_picture;
    let act = d.act(move |wb| wb.blots_only_picture(!on));
    Some(
        column()
            .gap(px(look::GAP_4))
            .child(
                row()
                    .gap(px(look::GAP_8))
                    .items_center()
                    .child(tick(
                        Some(on),
                        !page.g.sending,
                        "This is the only picture I have",
                        move |_| act(),
                    ))
                    .child(t("This is the only picture I have")),
            )
            .child(muted(if on {
                BLOT_DISPLAY_WARNING.to_string()
            } else {
                "A picture saved for a figure had its brightness changed when it was saved. Measure it only when the imager’s own picture is gone.".to_string()
            })),
    )
}

fn antibodies_box(page: &Page, d: &Do) -> Option<View> {
    let rows = page.g.antibodies.as_ref()?;
    let mut table = table_box()
        .w_full()
        .test_id("blots-antibodies-table")
        .max_w(px(1000.0))
        .child(
            table_row(true, false)
                .child(cell(Some(120.0), bold("Protein")))
                .child(cell(Some(160.0), bold("Maker")))
                .child(cell(Some(150.0), bold("Catalogue number")))
                .child(cell(Some(120.0), bold("Lot")))
                .child(cell(Some(150.0), bold("RRID")))
                .child(cell(None, bold("Dilution"))),
        );
    for (i, r) in rows.iter().enumerate() {
        table = table.child(
            table_row(false, i % 2 == 1)
                .child(cell(Some(120.0), cell_text(r.protein.clone())))
                .child(
                    cell(Some(160.0), field(r.maker, "Cell Signaling").w(px(148.0)))
                        .child(typed(r.maker)),
                )
                .child(
                    cell(Some(150.0), field(r.catalogue, "5365").w(px(138.0)))
                        .child(typed(r.catalogue)),
                )
                .child(cell(Some(120.0), field(r.lot, "Optional").w(px(108.0))).child(typed(r.lot)))
                .child(
                    cell(Some(150.0), field(r.rrid, "AB_10695057").w(px(138.0)))
                        .child(typed(r.rrid)),
                )
                .child(
                    cell(None, field(r.dilution, "1:1000").w(px(100.0))).child(typed(r.dilution)),
                ),
        );
    }
    Some(
        column()
            .gap(px(look::GAP_6))
            .test_id("blots-antibodies")
            .child(bold("Antibodies"))
            .child(muted(
                "For the methods, as journals ask: “catalog, lot and RRID numbers where appropriate”.",
            ))
            .child(scrolling_table(table, 810.0))
            .child(
                row()
                    .gap(px(look::GAP_8))
                    .child(button(
                        "Cancel",
                        Kind::Plain,
                        true,
                        "blots-antibodies-cancel",
                        d.act(|wb| wb.blots_antibodies(false)),
                    ))
                    .child(button(
                        "Save the Antibodies",
                        Kind::Primary,
                        !page.g.sending,
                        "blots-antibodies-save",
                        d.act(|wb| wb.blots_save_antibodies()),
                    )),
            ),
    )
}

fn loading_card(b: &GuidedBlots) -> Option<View> {
    let used: Vec<&BlotPicture> = b.pictures.iter().filter(|p| measured(b, p)).collect();
    let total = used.iter().any(|p| p.role == BlotRole::LoadingTotal);
    let one: Vec<String> = used
        .iter()
        .filter(|p| p.role == BlotRole::LoadingProtein)
        .map(|p| shows(p))
        .collect();
    let words = match (total, one.first()) {
        (true, Some(protein)) => format!(
            "Total protein and {protein} are both here. Normalise will suggest total protein: it uses the whole lane, and one protein can change with the treatment or run out of range."
        ),
        (true, None) => "Total protein is here: Normalise will use the whole lane to even out the loading.".to_string(),
        (false, Some(protein)) => format!(
            "{protein} is the loading control. Normalise will check that it stays steady across the groups."
        ),
        (false, None) => "No loading control yet. Say which picture shows total protein or one steady protein, so Normalise can even out the loading.".to_string(),
    };
    Some(card("Loading control", 300.0).child(muted(words)))
}

pub fn blots_body(page: &Page, d: &Do) -> View {
    let b = page.blots;
    let p = gp();
    let mut head = column()
        .gap(px(look::GAP_8))
        .child(title("Your blots"))
        .child(prose(explained(b)))
        .child(muted(LINKED));
    if !b.pictures.is_empty() {
        head = head.child(bold(summary_line(b)));
    }
    let mut results = column().gap(px(look::GAP_8));
    if let Some(error) = &page.g.error {
        results = results.child(line(error.clone(), p.err).max_w(px(760.0)));
    }
    if page.g.needs_tools
        && let Some(wb) = &d.0
    {
        let (cancel, made) = (wb.clone(), wb.clone());
        results = results
            .child(muted(format!(
                "Sandhill reads the pictures with sandhill-imaging, its picture readers, on {}. Make it once; the pictures are read as soon as it is there.",
                page.device
            )))
            .child(crate::images::review_hook::files_review(
                wb,
                std::rc::Rc::new(move || cancel.blots_update(|g| g.needs_tools = false)),
                std::rc::Rc::new(move || made.blots_read()),
            ));
    }
    if b.pictures.is_empty() {
        if page.g.reading {
            results = results.child(mark_line(
                Mark::Busy,
                format!("Reading the pictures on {}…", page.device),
                false,
            ));
        }
        let notes = column().gap(px(look::GAP_6));
        return split(page.wide, head, results, notes);
    }
    results = results
        .child(show_bands(page, d))
        .child(pictures_table(page, d))
        .children(only_picture(page, d))
        .children(antibodies_box(page, d))
        .child(thumbnails(page));
    let mut notes = column()
        .gap(px(look::GAP_6))
        .child(notes_head(&b.picture_checks));
    notes = check_lines(notes, &b.picture_checks);
    let named = b.edits.antibodies.len();
    notes = notes
        .children(loading_card(b))
        .child(
            card("Antibodies", 300.0)
                .child(muted(if named == 0 {
                    "Optional. The maker, catalogue number and dilution of each antibody go into the methods, as journals ask.".to_string()
                } else {
                    format!(
                        "{named} {} named for the methods.",
                        if named == 1 { "antibody" } else { "antibodies" }
                    )
                }))
                .child(button(
                    if named == 0 {
                        "Add the Antibodies…"
                    } else {
                        "Change the Antibodies…"
                    },
                    Kind::Plain,
                    page.g.antibodies.is_none(),
                    "blots-antibodies-open",
                    d.act(|wb| wb.blots_antibodies(true)),
                )),
        )
        .child(look_at_note("each picture’s brightest pixel. At 65,535 the camera ran out of room; under about 2,000 the bands are close to the noise. The pictures below should be the blots you remember, the right way up."));
    split(page.wide, head, results, notes)
}

pub fn blots_footer(page: &Page, d: &Do) -> View {
    let b = page.blots;
    let busy = page.g.sending || page.g.reading;
    let add = button(
        "Add Pictures…",
        Kind::Plain,
        !busy,
        "blots-add-pictures",
        d.act(|wb| wb.blots_add_pictures()),
    );
    if b.pictures.is_empty() {
        return plain_bar(
            if page.g.reading {
                "Reading the pictures…".into()
            } else {
                "The pictures aren’t read yet.".into()
            },
            vec![
                add,
                button(
                    "Read the Pictures",
                    Kind::Primary,
                    !busy,
                    "guided-continue",
                    d.act(|wb| wb.blots_read()),
                ),
            ],
        );
    }
    let any = b.pictures.iter().any(|p| measured(b, p));
    let (mark, message) = if any {
        warning_line(
            warnings(&b.picture_checks),
            "The pictures are read. Continue to the lanes.",
        )
    } else {
        (
            Mark::Warn,
            "Say what a picture shows, or tick “This is the only picture I have”.".into(),
        )
    };
    bar(
        mark,
        message,
        vec![
            add,
            button(
                "Continue",
                Kind::Primary,
                any && !busy,
                "guided-continue",
                d.act(|wb| wb.blots_continue()),
            ),
        ],
    )
}

// ---- Your samples ------------------------------------------------------------

pub fn samples_body(page: &Page, d: &Do) -> View {
    let b = page.blots;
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
        let act = d.act(move |wb| wb.blots_unit(unit));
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
        .test_id("blots-samples")
        .max_w(px(900.0))
        .child(
            table_row(true, false)
                .child(cell(Some(60.0), bold("Keep")))
                .child(cell(Some(180.0), bold("Sample")))
                .child(cell(Some(100.0), bold("Lanes")))
                .child(cell(Some(180.0), bold("Group")))
                .child(cell(None, bold("Experiment"))),
        );
    for (i, r) in page.g.samples.iter().enumerate() {
        let lanes = b
            .samples
            .rows
            .iter()
            .find(|s| s.sample == r.sample)
            .map_or(0, |s| s.fields);
        let keep = d.act(move |wb| {
            wb.blots_keep(
                i,
                !wb.guide
                    .blots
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
                .child(cell(Some(100.0), cell_text(lanes.to_string())))
                .child(
                    cell(
                        Some(180.0),
                        field(r.group, "Its group")
                            .w(px(160.0))
                            .test_id(&format!("blots-group-{i}")),
                    )
                    .child(typed(r.group)),
                )
                .child(
                    cell(
                        None,
                        field(r.experiment, "Optional")
                            .w(px(160.0))
                            .test_id(&format!("blots-experiment-{i}")),
                    )
                    .child(typed(r.experiment)),
                ),
        );
    }
    results = results.child(scrolling_table(table, 690.0));
    let checks: Vec<GuidedCheck> = b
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
            "Each group was guessed from a lane’s sample name (Veh_1 is Veh). An experiment pairs the lanes of cells grown and treated on the same day; the same sample in two lanes is averaged.",
        )))
        .child(look_at_note("each sample should be one culture, animal or person, and each group the treatment you gave it."));
    split(page.wide, head, results, notes)
}

pub fn samples_footer(page: &Page, d: &Do) -> View {
    let ready = page.g.unit.is_some() && !page.g.samples.is_empty();
    plain_bar(
        if ready {
            "Save the samples to continue.".into()
        } else if page.g.samples.is_empty() {
            "Name the samples in Lanes first.".into()
        } else {
            "Say what one sample is to continue.".into()
        },
        vec![button(
            "Save the Samples",
            Kind::Primary,
            ready && !page.g.sending,
            "guided-continue",
            d.act(|wb| wb.blots_save_samples()),
        )],
    )
}
