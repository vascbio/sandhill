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
use crate::quick::guided::fitted::{self, Fitted, Held, col, listed, said, strong, tinted};
use crate::quick::guided::images::view::{
    Act, Do, Mark, bar, card, dropped, mark_line, muted, plain_bar, split,
};
use crate::quick::guided::reads::view::{table_box, table_row, tick, title};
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

fn brightest(p: &BlotPicture) -> Held {
    if p.saturated == 0 {
        return said(thousands(p.brightest.round() as i64));
    }
    let top = p.top.unwrap_or(p.brightest);
    let words = format!(
        "{} · {} {}",
        thousands(top as i64),
        thousands(p.saturated as i64),
        if p.saturated == 1 { "pixel" } else { "pixels" }
    );
    tinted(words, gp().warn)
}

fn pictures_table(page: &Page, d: &Do) -> View {
    let b = page.blots;
    let membranes = b.pictures.iter().map(|p| p.membrane).max().unwrap_or(1);
    let mut table = Fitted::new(vec![
        col("Picture", 140.0),
        col("Shows", 160.0),
        col("It is", 214.0),
        col("Membrane", 74.0),
        col("Pixels", 100.0).number(),
        col("Depth", 70.0),
        col("Brightest pixel", 150.0).number().grows(),
    ]);
    // The proteins whole in their fields.
    let shows_w = look::columns::field(
        (b.pictures.iter())
            .filter_map(|p| page.g.protein(&p.id))
            .map(|name| name.get_untracked())
            .chain(["What it shows".into()]),
        96.0,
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
        let mut shows = vec![match page.g.protein(&p.id) {
            Some(name) => {
                let shows = field(name, "What it shows")
                    .w(px(shows_w))
                    .test_id(&format!("blots-shows-{i}"));
                Held::new(shows, shows_w).and(typed(name))
            }
            None => said(p.protein.clone().unwrap_or_default()),
        }];
        if p.guessed && p.protein.is_some() {
            shows.push(fitted::guess(guess_tag()));
        }
        table.row(
            table_row(false, i % 2 == 1),
            vec![
                fitted::file(file_name(&p.file)),
                Held::line(shows),
                dropped(p.role.label(), 202.0, &format!("blots-role-{i}"), roles),
                dropped(
                    &p.membrane.to_string(),
                    56.0,
                    &format!("blots-membrane-{i}"),
                    homes,
                ),
                said(format!(
                    "{} × {}",
                    thousands(i64::from(p.width)),
                    thousands(i64::from(p.height))
                )),
                said(depth(p)),
                brightest(p),
            ],
        );
    }
    if !b.aside.is_empty() {
        let figure = b.aside.iter().all(|a| a.display_copy);
        let why = if figure {
            "Saved for a figure: the brightness was changed when it was saved, so it can’t be measured."
        } else {
            "Not measured: each with why."
        };
        table.across(
            table_row(true, false),
            strong("Set aside"),
            listed(why, gp().text),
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
            let muted = gp().muted;
            table.across(
                table_row(false, i % 2 == 1),
                fitted::file_in(file_name(&a.file), muted),
                listed(why, muted),
            );
        }
    }
    table.draw(table_box().test_id("blots-pictures"), 0.0)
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
    let mut table = Fitted::new(vec![
        col("Protein", 120.0),
        col("Maker", 160.0),
        col("Catalogue number", 150.0),
        col("Lot", 120.0),
        col("RRID", 150.0),
        col("Dilution", 110.0).grows(),
    ]);
    // Each field with all that the column's fields hold, and its hint.
    let fits = |value: fn(&super::AntibodyRow) -> Signal<String>, hint: &str, least: f32| {
        let values = rows.iter().map(|r| value(r).get_untracked());
        look::columns::field(values.chain([hint.to_string()]), least)
    };
    let maker_w = fits(|r| r.maker, "Cell Signaling", 148.0);
    let catalogue_w = fits(|r| r.catalogue, "5365", 138.0);
    let lot_w = fits(|r| r.lot, "Optional", 108.0);
    let rrid_w = fits(|r| r.rrid, "AB_10695057", 138.0);
    let dilution_w = fits(|r| r.dilution, "1:1000", 100.0);
    let typing = |value: Signal<String>, hint: &str, width: f32| {
        Held::new(field(value, hint).w(px(width)), width).and(typed(value))
    };
    for (i, r) in rows.iter().enumerate() {
        table.row(
            table_row(false, i % 2 == 1),
            vec![
                said(r.protein.clone()),
                typing(r.maker, "Cell Signaling", maker_w),
                typing(r.catalogue, "5365", catalogue_w),
                typing(r.lot, "Optional", lot_w),
                typing(r.rrid, "AB_10695057", rrid_w),
                typing(r.dilution, "1:1000", dilution_w),
            ],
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
            .child(table.draw(table_box().test_id("blots-antibodies-table"), 1000.0))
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
    let mut table = Fitted::new(fitted::samples_columns("Lanes", 100.0));
    let group_w = look::columns::field(
        page.g.samples.iter().map(|r| r.group.get_untracked()),
        160.0,
    );
    let experiment_w = look::columns::field(
        page.g.samples.iter().map(|r| r.experiment.get_untracked()),
        160.0,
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
        let kept = tick(
            Some(r.keep),
            true,
            &format!("Keep {}", r.sample),
            move |_| keep(),
        );
        let group = field(r.group, "Its group")
            .w(px(group_w))
            .test_id(&format!("blots-group-{i}"));
        let experiment = field(r.experiment, "Optional")
            .w(px(experiment_w))
            .test_id(&format!("blots-experiment-{i}"));
        table.row(
            table_row(false, i % 2 == 1),
            vec![
                Held::new(kept, look::icon()).and(yes_no(r.keep)),
                said(r.sample.clone()),
                said(lanes.to_string()),
                Held::new(group, group_w).and(typed(r.group)),
                Held::new(experiment, experiment_w).and(typed(r.experiment)),
            ],
        );
    }
    results = results.child(table.draw(table_box().test_id("blots-samples"), 900.0));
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
