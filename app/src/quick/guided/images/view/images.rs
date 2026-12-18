//! Your images (drawn as `i-before`, `r-mac`, `r-making`, `i-read`,
//! `i-confirmed`, `i-each`, `i-staining` and the formats `f-*`): the files
//! found by name, sandhill-imaging's review the first time, making it and
//! reading the files as jobs, then a row per sample to confirm, the field
//! table, how the fields were chosen, the z-stacks and the display copies.

use nsh_core::prelude::*;
use sandhill_proto::{ImageField, ImageProjection, ReadsToolsState};

use super::super::review::{ReviewActions, ReviewPage, review_view};
use super::super::{Work, run, sample_groups, words};
use super::{
    Actions, Mark, Page, WIDE, bar, card, cell, cell_text, dropdown, mark, mark_line, muted,
    number_cell, plain_bar, running_footer,
};
use crate::look;
use crate::quick::guided::copying::{typed, yes_no};
use crate::quick::guided::reads::view::{scrolling_table, table_box, table_row, tick, title};
use crate::quick::guided::view::{bold, column, prose, row, t};
use crate::quick::single_cell::python::download::decimal_size;
use crate::quick::view::{field, gp, line, pill, small_button};
use crate::welcome::widgets::Kind;

/// Where Your images is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// sandhill-imaging is being looked for.
    Looking,
    /// It isn't there: the review.
    Review,
    Making,
    Reading,
    /// Nothing could be read.
    Nothing,
    Read,
}

pub fn phase(page: &Page) -> Phase {
    let g = page.g;
    // The cell finding add-on is added by the same kind of job; Find the
    // cells shows that one, not Your images.
    if g.running(Work::Tools) && g.cells.after_tools.is_none() {
        return Phase::Making;
    }
    if g.running(Work::Read) {
        return Phase::Reading;
    }
    let imaging = page.imaging;
    if !imaging.fields.is_empty() {
        return Phase::Read;
    }
    if !imaging.aside.is_empty() {
        return Phase::Nothing;
    }
    match &g.review {
        None => Phase::Looking,
        Some(Ok(r)) if r.tools.plan.state == ReadsToolsState::Ready => Phase::Reading,
        Some(_) => Phase::Review,
    }
}

fn head() -> View {
    column()
        .child(title("Your images"))
        .child(prose(words::IMAGES_EXPLAINED))
        .child(muted(words::LINKED))
}

/// The page above the footer.
pub fn images_body(page: &Page, a: &Actions) -> View {
    let mut body = column().gap(px(look::GAP_8)).child(head());
    let p = gp();
    if let Some(error) = &page.g.error {
        body = body.child(line(error.clone(), p.err).max_w(px(WIDE)));
    }
    // A read that found nothing says why in the reasons below, not as a
    // failure.
    let none_read = page.imaging.fields.is_empty() && !page.imaging.aside.is_empty();
    if let Some((work, log)) = &page.g.failed
        && (*work == Work::Tools || *work == Work::Read && !none_read)
    {
        body = body.child(failed(*work, log, a));
    }
    match phase(page) {
        Phase::Looking => body
            .child(mark_line(
                Mark::Ok,
                words::found_by_name(page.imaging),
                false,
            ))
            .child(muted(format!(
                "Looking for sandhill-imaging on {}…",
                words::lower_mac(page.device)
            ))),
        Phase::Review => before(page, a, body),
        Phase::Making => making(page, body),
        Phase::Reading => reading(page, body),
        Phase::Nothing => nothing(page, a, body),
        Phase::Read => read(page, a, body),
    }
}

fn failed(work: Work, log: &str, a: &Actions) -> View {
    let p = gp();
    let what = match work {
        Work::Tools => "sandhill-imaging couldn’t be made.",
        _ => "Reading the images stopped before the end.",
    };
    let again = if work == Work::Tools {
        a.retry_review.clone()
    } else {
        a.read.clone()
    };
    column()
        .child(mark_line(Mark::No, what, true))
        .children((!log.is_empty()).then(|| {
            view()
                .p(px(look::GAP_8))
                .max_w(px(WIDE))
                .rounded(px(look::CONTROL_RADIUS))
                .bg(p.ink(look::ROW_HOVER))
                .child(
                    text(log.to_string())
                        .font_family(look::mono_family)
                        .text_size(move || px(look::small()))
                        .select_text(),
                )
        }))
        .child(
            row().child(
                small_button("Try Again", Kind::Plain, true, move || again())
                    .test_id("images-try-again"),
            ),
        )
}

/// The first time: the files found by name, then the review.
fn before(page: &Page, a: &Actions, body: View) -> View {
    let mut body = body
        .child(mark_line(
            Mark::Ok,
            words::found_by_name(page.imaging),
            false,
        ))
        .child(mark_line(
            Mark::Note,
            words::not_there_yet(page.device),
            false,
        ));
    if let Some(Ok(review)) = &page.g.review {
        let actions = ReviewActions {
            command: a.review_command.clone(),
            all: a.review_all.clone(),
            allow: a.allow.clone(),
        };
        body = body.child(review_view(
            &ReviewPage {
                review,
                device: page.device,
                server: page.server,
                stats: page.g.stats.as_ref(),
                show_command: page.g.show_command,
                show_all: page.g.show_all,
                allow_node: page.g.allow_node,
            },
            &actions,
        ));
    } else if let Some(Err(err)) = &page.g.review {
        body = body.child(mark_line(Mark::No, err.clone(), true));
    }
    body
}

/// Making sandhill-imaging, as a job.
fn making(page: &Page, body: View) -> View {
    let running = page.g.running.as_ref();
    let progress = running
        .and_then(|r| run::progress_line(&r.job.output))
        .unwrap_or_else(|| "Fetching Sandhill’s tested list for sandhill-imaging.".into());
    body.child(
        column()
            .gap(px(look::GAP_4))
            .max_w(px(WIDE))
            .child(mark_line(Mark::Busy, progress, false))
            .child(mark_line(
                Mark::Later,
                format!(
                    "Then: checking each package against the tested list, and reading the {}.",
                    words::n(page.imaging.sources.len(), "file", "files")
                ),
                false,
            )),
    )
    .child(muted(words::GO_ON))
}

/// Reading the files, as a job.
fn reading(page: &Page, body: View) -> View {
    let progress = page
        .g
        .running
        .as_ref()
        .and_then(|r| run::progress_line(&r.job.output))
        .unwrap_or_else(|| "Starting the reader…".into());
    body.child(mark_line(
        Mark::Ok,
        words::found_by_name(page.imaging),
        false,
    ))
    .child(mark_line(Mark::Busy, progress, false))
    .child(muted(words::GO_ON))
}

/// Nothing readable: why, and how to export the files.
fn nothing(page: &Page, a: &Actions, body: View) -> View {
    let (again, choose) = (a.read.clone(), a.change_folder.clone());
    let busy = page.sending();
    body.child(mark_line(
        Mark::No,
        words::nothing_readable(page.imaging),
        true,
    ))
    .child(muted(words::UNREADABLE_NOTE))
    .child(
        row()
            .child(
                small_button("Choose Another Folder…", Kind::Plain, !busy, move || {
                    choose()
                })
                .test_id("images-choose-folder"),
            )
            .child(
                small_button("Read Again", Kind::Plain, !busy, move || again())
                    .test_id("images-read-again"),
            ),
    )
    .child(set_aside(page, a))
    .children(super::addon::addon_card(page, a))
}

/// Pictures saved for display alone (drawn as `f-display`, question 481):
/// the microscope's own files, or counts and areas without brightness.
fn display_choice(page: &Page, a: &Actions) -> View {
    let busy = page.sending() || page.g.running.is_some();
    let choose = a.change_folder.clone();
    let files = small_button(
        "Choose the Microscope Files…",
        Kind::Plain,
        !busy,
        move || choose(),
    )
    .test_id("images-choose-files");
    if page.imaging.settings.without_brightness && page.confirmed() {
        return column()
            .child(mark_line(Mark::Ok, words::WITHOUT_BRIGHTNESS, false))
            .child(row().child(files));
    }
    // Areas need the pixel size: typed above first, when the pictures
    // don't carry it.
    let without = a.without_brightness.clone();
    row().child(files).child(after_pixel(page, move |typed| {
        let without = without.clone();
        small_button(
            "Go On Without Brightness",
            Kind::Primary,
            !busy && typed,
            move || without(),
        )
        .test_id("images-without-brightness")
    }))
}

/// A button that waits for the pixel size when the files don't carry it:
/// `make(typed)` drawn again on its own as it is typed, so the pixel
/// field keeps the keyboard.
fn after_pixel(page: &Page, make: impl Fn(bool) -> View + 'static) -> View {
    let needs = words::needs_pixel(page.imaging);
    let pixel = page.g.draft.as_ref().map(|d| d.pixel);
    view().flex_none().child(dynamic(move || {
        let typed = !needs || pixel.is_some_and(|p| !p.get().trim().is_empty());
        make(typed)
    }))
}

/// The joined table's Field and Sample columns: wide enough for an
/// ImageXpress plate, well and site.
const JOINED_FIELD: f32 = 230.0;
const JOINED_SAMPLE: f32 = 190.0;

/// Channels in separate files (drawn as `f-sep`): how they were joined,
/// a row per joined field, and Change the Endings… for names Sandhill
/// doesn't know.
fn joined_section(page: &Page, a: &Actions) -> Option<View> {
    let imaging = page.imaging;
    let joined = words::joined(imaging);
    let lonely = if joined.is_empty() {
        Some(words::one_channel_line(imaging)?)
    } else {
        None
    };
    let p = gp();
    let mut section = column().gap(px(look::GAP_6));
    if let Some(lonely) = lonely {
        section = section.child(mark_line(Mark::Note, lonely, false));
    } else if joined.len() < imaging.fields.len() {
        section = section.child(mark_line(
            Mark::Ok,
            words::joined_line(imaging, &joined),
            false,
        ));
    }
    if !joined.is_empty() {
        const SHOWN: usize = 6;
        let head = |s: &str| t(s.to_string()).font_weight(FontWeight::SEMIBOLD);
        let confirmed = page.confirmed();
        let mut b = table_box().child(
            table_row(true, false)
                .child(cell(Some(JOINED_FIELD), head("Field")))
                .child(cell(Some(JOINED_SAMPLE), head("Sample")))
                .child(cell(None, head("Channel files")))
                .child(cell(Some(120.0), head("Joined by"))),
        );
        for (ix, j) in joined.iter().take(SHOWN).enumerate() {
            let mut sample = view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_4))
                .w_full()
                .min_w(px(0.0))
                .child(cell_text(j.field.sample.clone()).min_w(px(0.0)));
            if !confirmed {
                sample = sample.child(guess_tag());
            }
            b = b.child(
                table_row(false, ix % 2 == 1)
                    .child(cell(Some(JOINED_FIELD), cell_text(j.field.name.clone())))
                    .child(cell(Some(JOINED_SAMPLE), sample))
                    .child(cell(
                        None,
                        cell_text(j.files.join(", ")).text_color(p.muted),
                    ))
                    .child(cell(Some(120.0), cell_text(j.endings.join(", ")))),
            );
        }
        section = section.child(scrolling_table(
            b,
            JOINED_FIELD + JOINED_SAMPLE + 240.0 + 120.0,
        ));
        if joined.len() > SHOWN {
            section = section.child(muted(format!(
                "And {} more; Each field lists every field.",
                words::n(joined.len() - SHOWN, "field", "fields")
            )));
        }
    }
    Some(
        section
            .child(endings_editor(page, a, &joined))
            .test_id("images-joined"),
    )
}

/// Change the Endings…, and once pressed, the endings to read again with.
fn endings_editor(page: &Page, a: &Actions, joined: &[words::Joined]) -> View {
    let busy = page.sending() || page.g.running.is_some();
    let custom = &page.imaging.settings.channel_endings;
    let Some(typed) = page.g.endings else {
        let now = if custom.is_empty() {
            words::endings_list(joined).join(", ")
        } else {
            custom.join(", ")
        };
        let ask = a.endings_ask.clone();
        return row().child(
            small_button("Change the Endings…", Kind::Plain, !busy, move || {
                ask(Some(now.clone()))
            })
            .test_id("images-endings"),
        );
    };
    let p = gp();
    let cancel = a.endings_ask.clone();
    look::on_escape({
        let cancel = cancel.clone();
        move || cancel(None)
    });
    let (read, usual, submit) = (a.endings.clone(), a.endings.clone(), a.endings.clone());
    let mut buttons = row().child(
        small_button("Cancel", Kind::Plain, true, move || cancel(None))
            .test_id("images-endings-cancel"),
    );
    if !custom.is_empty() {
        buttons = buttons.child(
            small_button("Use the Usual Endings", Kind::Plain, !busy, move || {
                usual(Vec::new())
            })
            .test_id("images-endings-usual"),
        );
    }
    // Drawn again on its own as the endings are typed, so the field keeps
    // the keyboard.
    buttons = buttons.child(view().child(dynamic(move || {
        let ready = !words::parse_endings(&typed.get()).is_empty();
        let read = read.clone();
        small_button(
            "Read Again with These Endings",
            Kind::Primary,
            ready && !busy,
            move || read(words::parse_endings(&typed.get_untracked())),
        )
        .test_id("images-endings-read")
    })));
    column()
        .gap(px(look::GAP_6))
        .max_w(px(WIDE))
        .p(px(look::GAP_8))
        .rounded(px(look::RADIUS))
        .border(px(look::HAIRLINE))
        .border_color(p.line)
        .child(t("Channel endings").font_weight(FontWeight::SEMIBOLD))
        .child(muted(words::ENDINGS_EXPLAINED))
        .child(
            field(typed, "_w1, _w2")
                .w(px(320.0))
                .auto_focus(true)
                .on_submit(move |text: &str| {
                    let endings = words::parse_endings(text);
                    if !endings.is_empty() {
                        submit(endings);
                    }
                })
                .test_id("images-endings-field"),
        )
        .child(buttons)
}

/// The files read: the checks, the summary, what was set aside, the table
/// and the cards.
fn read(page: &Page, a: &Actions, body: View) -> View {
    let imaging = page.imaging;
    let confirmed = page.confirmed();
    // Every field joined from one-channel files: the drawing's first line
    // says so in place of the formats.
    let joined = words::joined(imaging);
    let first = if !joined.is_empty() && joined.len() == imaging.fields.len() {
        words::joined_line(imaging, &joined)
    } else {
        words::read_line(imaging)
    };
    let mut body = body.child(mark_line(Mark::Ok, first, false));
    body = body.child(match words::same_channels(imaging) {
        Some(line) => mark_line(Mark::Ok, line, false),
        None => mark_line(
            Mark::Warn,
            "The fields don’t all have the same channels: Channels asks which is which.",
            true,
        ),
    });
    body = body.child(if confirmed {
        mark_line(Mark::Ok, words::confirmed(imaging), false)
    } else {
        mark_line(Mark::Warn, words::guesses(imaging), true)
    });
    if words::has_oir(imaging) {
        body = body.child(mark_line(Mark::Warn, words::OIR_NOTE, true));
    }
    if let Some(display) = words::display_only(imaging) {
        body = body
            .child(mark_line(Mark::Warn, display, true))
            .child(muted(words::DISPLAY_ONLY_NOTE));
    }
    if words::needs_pixel(imaging) {
        body = body.child(pixel_row(page));
    }
    body = body.child(bold(words::summary(imaging)).max_w(px(WIDE + 160.0)));
    if words::only_display(imaging) {
        body = body.child(display_choice(page, a));
    }
    if !imaging.aside.is_empty() {
        body = body
            .child(set_aside(page, a))
            .children(super::addon::addon_card(page, a));
    }
    if let Some(section) = joined_section(page, a) {
        body = body.child(section);
    }
    body.child(
        view()
            .gap(px(look::GAP_8))
            .min_w(px(0.0))
            .child(table(page, a))
            .child(cards(page, a)),
    )
}

/// "Pixel size [ ] µm per pixel", typed once.
fn pixel_row(page: &Page) -> View {
    let Some(draft) = page.g.draft.as_ref() else {
        return view();
    };
    column()
        .child(mark_line(Mark::Warn, words::NO_PIXEL, true))
        .child(
            row()
                .child(t("Pixel size"))
                .child(
                    field(draft.pixel, "0.65")
                        .w(px(72.0))
                        .test_id("images-pixel"),
                )
                .child(t("µm per pixel"))
                .child(line(words::PIXEL_HINT, gp().muted)),
        )
}

/// "Set aside", each file with its mark and reason; Add Bio-Formats… when
/// some could be read by it (drawn as `bfRows`, question 547).
fn set_aside(page: &Page, a: &Actions) -> View {
    let imaging = page.imaging;
    let p = gp();
    let for_bio = imaging
        .aside
        .iter()
        .filter(|s| super::super::addons_run::for_bio_formats(s))
        .count();
    let mut head = row().child(
        // With Add Bio-Formats… beside it, the count too (`bfRows`).
        t(if for_bio > 0 {
            format!(
                "Set aside: {}",
                words::n(imaging.aside.len(), "file", "files")
            )
        } else {
            "Set aside".to_string()
        })
        .font_weight(FontWeight::MEDIUM)
        .flex_1(),
    );
    if for_bio > 0 && page.g.addon.is_none() {
        let open = a
            .cells
            .act(|wb| wb.images_addon_open(sandhill_proto::ImagingAddon::BioFormats));
        head = head.child(
            small_button(
                "Add Bio-Formats…",
                Kind::Plain,
                !page.sending(),
                move || open(),
            )
            .test_id("images-bio-formats"),
        );
    }
    let mut list = column()
        .gap(px(look::GAP_4))
        .max_w(px(WIDE + 60.0))
        .child(head);
    for aside in &imaging.aside {
        let kind = if words::aside_unreadable(aside) {
            Mark::No
        } else {
            Mark::Warn
        };
        list = list.child(
            view()
                .flex_row()
                .items_start()
                .gap(px(look::GAP_6))
                .child(view().mt(px(look::GAP_2)).flex_none().child(mark(kind)))
                .child(
                    text(words::file_name(&aside.file).to_string())
                        .font_family(look::mono_family)
                        .text_size(move || px(look::small() - 0.5))
                        .flex_none(),
                )
                .child(
                    line(format!("· {}", words::aside_reason(aside)), p.muted)
                        .flex_1()
                        .min_w(px(0.0)),
                ),
        );
    }
    // Fields left out at import (overlapping tiles) say so too.
    for field in imaging.fields.iter().filter(|f| f.exclusion.is_some()) {
        list = list.child(
            view()
                .flex_row()
                .items_start()
                .gap(px(look::GAP_6))
                .child(
                    view()
                        .mt(px(look::GAP_2))
                        .flex_none()
                        .child(mark(Mark::Warn)),
                )
                .child(
                    line(
                        format!(
                            "{} · left out: {}",
                            field.name,
                            field.exclusion.clone().unwrap_or_default()
                        ),
                        p.muted,
                    )
                    .flex_1(),
                ),
        );
    }
    list
}

/// By sample | Each field, then the table.
fn table(page: &Page, a: &Actions) -> View {
    let each = page.g.draft.as_ref().is_some_and(|d| d.each_field);
    let (by, by_field) = (a.each_field.clone(), a.each_field.clone());
    let pills = view()
        .flex_row()
        .self_start()
        .gap(px(look::GAP_2))
        .p(px(look::GAP_2))
        .rounded_full()
        .bg(gp().ink(look::ROW_HOVER))
        .child(pill("By sample", !each, move || by(false)).test_id("images-by-sample"))
        .child(pill("Each field", each, move || by_field(true)).test_id("images-each-field"));
    let table = if each {
        each_field(page)
    } else {
        by_sample(page, a)
    };
    column().child(pills).child(table)
}

const USE: f32 = 58.0;
const SAMPLE: f32 = 178.0;
const ROLE: f32 = 168.0;
const FIELDS: f32 = 54.0;
const SLICES: f32 = 72.0;
const SIZE: f32 = 76.0;
const MORE: f32 = 30.0;

/// A row per sample: Use, the name (a guess until confirmed), Role, the
/// fields, files, slices and size, and its menu.
fn by_sample(page: &Page, a: &Actions) -> View {
    let p = gp();
    let Some(draft) = page.g.draft.as_ref() else {
        return view();
    };
    let confirmed = page.confirmed();
    let busy = page.sending() || page.g.running.is_some();
    let groups = sample_groups(page.imaging);
    let all_used = groups
        .iter()
        .all(|(_, _, fields)| fields.iter().all(|f| f.exclusion.is_none()));
    let mut b = table_box().child(
        table_row(true, false)
            .child(cell(
                Some(USE),
                row()
                    .gap(px(look::GAP_4))
                    .child(tick(Some(all_used), false, "Use every sample", |_| {}))
                    .child(t("Use").font_weight(FontWeight::SEMIBOLD)),
            ))
            .child(cell(
                Some(SAMPLE),
                t("Sample").font_weight(FontWeight::SEMIBOLD),
            ))
            .child(cell(
                Some(ROLE),
                t("Role").font_weight(FontWeight::SEMIBOLD),
            ))
            .child(number_cell(FIELDS, "Fields").font_weight(FontWeight::SEMIBOLD))
            .child(cell(None, t("Files").font_weight(FontWeight::SEMIBOLD)))
            .child(cell(
                Some(SLICES),
                t("Slices").font_weight(FontWeight::SEMIBOLD),
            ))
            .child(number_cell(SIZE, "Size"))
            .child(cell(Some(MORE), view())),
    );
    for (ix, row_draft) in draft.rows.iter().enumerate() {
        let fields: Vec<&ImageField> = row_draft
            .fields
            .iter()
            .filter_map(|id| page.imaging.fields.iter().find(|f| f.id == *id))
            .collect();
        let used = fields.iter().any(|f| f.exclusion.is_none());
        let use_sample = a.use_sample.clone();
        let role_now = row_draft.role_now.get();
        let roles: Vec<(String, bool, super::Act)> = words::ROLES
            .iter()
            .map(|role| {
                let set = a.role.clone();
                let role = *role;
                (
                    words::role_label(role).to_string(),
                    role == role_now,
                    std::rc::Rc::new(move || set(ix, role)) as super::Act,
                )
            })
            .collect();
        let open = a.open_field.clone();
        let first = fields.first().map(|f| f.id.clone());
        let slices = words::span(fields.iter().map(|f| f.slices)).unwrap_or_default();
        let mut name = view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_4))
            .child(
                field(row_draft.name, "Sample")
                    .w(px(112.0))
                    .test_id(&format!("images-sample-{ix}")),
            )
            .child(typed(row_draft.name));
        if !confirmed {
            name = name.child(guess_tag());
        }
        let row_view = table_row(false, ix % 2 == 1)
            .child(
                cell(
                    Some(USE),
                    tick(Some(used), !busy, "Use this sample", move |on| {
                        use_sample(ix, on)
                    }),
                )
                .child(yes_no(used)),
            )
            .child(cell(Some(SAMPLE), name))
            .child(cell(
                Some(ROLE),
                dropdown(
                    words::role_label(role_now),
                    150.0,
                    &format!("images-role-{ix}"),
                    roles,
                ),
            ))
            .child(number_cell(FIELDS, fields.len().to_string()))
            .child(cell(
                None,
                cell_text(words::files_cell(&fields)).text_color(p.muted),
            ))
            .child(cell(Some(SLICES), cell_text(slices)))
            .child(number_cell(SIZE, decimal_size(words::row_bytes(&fields))))
            .child(cell(
                Some(MORE),
                view()
                    .role(AccessibilityRole::Button)
                    .label("Look at the fields".to_string())
                    .test_id(&format!("images-look-{ix}"))
                    .on_press(move || {
                        if let Some(id) = &first {
                            open(id.clone());
                        }
                    })
                    .child(crate::icons::icon("more", look::icon, p.muted)),
            ));
        b = b.child(if used {
            row_view
        } else {
            row_view.opacity(0.55)
        });
    }
    scrolling_table(
        b,
        USE + SAMPLE + ROLE + FIELDS + 200.0 + SLICES + SIZE + MORE,
    )
}

fn guess_tag() -> View {
    let p = gp();
    view()
        .flex_none()
        .px(px(4.0))
        .rounded(px(4.0))
        .bg(p.ink(8.0))
        .child(
            text("Guess")
                .select_none()
                .text_size(px(10.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.muted),
        )
}

/// Each field, as fields.tsv keeps them.
fn each_field(page: &Page) -> View {
    let p = gp();
    let head = |s: &str| t(s.to_string()).font_weight(FontWeight::SEMIBOLD);
    let mut b = table_box().child(
        table_row(true, false)
            .child(cell(None, head("File")))
            .child(cell(Some(62.0), head("Series")))
            .child(cell(Some(96.0), head("Sample")))
            .child(cell(Some(72.0), head("Channels")))
            .child(cell(Some(56.0), head("Slices")))
            .child(cell(Some(100.0), head("Pixels")))
            .child(cell(Some(96.0), head("µm per pixel")))
            .child(cell(Some(58.0), head("Bits")))
            .child(number_cell(70.0, "Size")),
    );
    let series_count = |file: &str| {
        page.imaging
            .fields
            .iter()
            .filter(|f| f.planes.first().is_some_and(|p| p.file == file))
            .count()
    };
    for (ix, f) in page.imaging.fields.iter().enumerate() {
        let file = f.planes.first().map(|p| p.file.clone()).unwrap_or_default();
        let series = f.planes.first().map_or(0, |p| p.series) + 1;
        let um = words::known(f.pixel_x_um)
            .or(page.imaging.settings.manual_pixel_um.map(|m| m[0]))
            .map_or_else(|| "unknown".to_string(), |v| words::number(v, 3));
        let bits = f
            .channels
            .first()
            .map(|c| format!("{}-bit", c.bit_depth.unwrap_or(c.stored_bits)))
            .unwrap_or_default();
        let r = table_row(false, ix % 2 == 1)
            .child(cell(None, cell_text(words::file_name(&file).to_string())))
            .child(cell(
                Some(62.0),
                cell_text(format!("{series} of {}", series_count(&file).max(1))),
            ))
            .child(cell(Some(96.0), cell_text(f.sample.clone())))
            .child(cell(Some(72.0), cell_text(f.channels.len().to_string())))
            .child(cell(Some(56.0), cell_text(f.slices.to_string())))
            .child(cell(
                Some(100.0),
                cell_text(format!("{} × {}", f.width, f.height)),
            ))
            .child(cell(Some(96.0), cell_text(um)))
            .child(cell(Some(58.0), cell_text(bits)))
            .child(number_cell(70.0, decimal_size(f.bytes)));
        b = b.child(if f.exclusion.is_some() {
            r.opacity(0.55)
        } else {
            r
        });
    }
    column()
        .child(scrolling_table(b, 200.0 + 62.0 + 96.0 + 72.0 + 56.0 + 100.0 + 96.0 + 58.0 + 70.0))
        .child(line(
            "fields.tsv in results/images holds the same, a row per field, with each file’s SHA-256 and every setting read.",
            p.muted,
        ))
}

/// How the fields were chosen, the z-stacks, the display copies.
fn cards(page: &Page, a: &Actions) -> View {
    let mut cards = view()
        .flex_row()
        .flex_wrap()
        .items_stretch()
        .gap(px(look::GAP_6))
        .child(chosen_card(page, a));
    if let Some(stacks) = words::stacks(page.imaging) {
        cards = cards.child(stacks_card(page, a, &stacks));
    }
    cards.child(copies_card(page, a))
}

fn chosen_card(page: &Page, a: &Actions) -> View {
    let chosen = page
        .g
        .draft
        .as_ref()
        .map_or(page.imaging.settings.field_choice, |d| d.field_choice);
    let busy = page.sending();
    let mut c = card("How the fields were chosen", 250.0).test_id("images-chosen");
    for (ix, choice) in words::CHOICES.iter().enumerate() {
        let set = a.choice.clone();
        let choice = *choice;
        let mut r = view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_6))
            .role(AccessibilityRole::Radio)
            .label(words::choice_label(choice).to_string())
            .test_id(&format!("images-chosen-{ix}"))
            .child(look::controls::radio(choice == chosen, look::icon_small))
            .child(t(words::choice_label(choice)));
        if !busy {
            r = r.on_press(move || set(choice));
        }
        c = c.child(r);
    }
    c.child(muted(words::choice_note(chosen)))
}

fn stacks_card(page: &Page, a: &Actions, stacks: &words::Stacks) -> View {
    let p = gp();
    let projection = page
        .g
        .draft
        .as_ref()
        .map_or(page.imaging.settings.projection, |d| d.projection);
    let (text_, warning) = words::stacks_text(stacks, projection);
    let set = a.projection.clone();
    let (label, next) = match projection {
        ImageProjection::Projection => ("Use the Sharpest Slice", ImageProjection::Sharpest),
        ImageProjection::Sharpest => ("Use the Projection", ImageProjection::Projection),
    };
    card("Z-stacks", 262.0)
        .test_id("images-stacks")
        .child(muted(text_))
        .children(warning.map(|w| t(w).text_color(p.warn)))
        .child(
            small_button(label, Kind::Plain, !page.sending(), move || set(next))
                .test_id("images-projection"),
        )
}

fn copies_card(page: &Page, a: &Actions) -> View {
    let c = card("Display copies", 236.0).test_id("images-copies");
    if page.g.delete_asked {
        let (cancel, delete) = (a.delete_ask.clone(), a.delete.clone());
        look::on_escape({
            let cancel = cancel.clone();
            move || cancel(false)
        });
        return c
            .child(t(words::DELETE_COPIES).font_weight(FontWeight::SEMIBOLD))
            .child(muted(words::DELETE_COPIES_NOTE))
            .child(
                row()
                    .child(
                        small_button("Cancel", Kind::Plain, true, move || cancel(false))
                            .test_id("images-delete-cancel"),
                    )
                    .child(
                        small_button("Delete", Kind::Danger, true, move || delete())
                            .test_id("images-delete-confirm"),
                    ),
            );
    }
    let ask = a.delete_ask.clone();
    let any = page.g.display_bytes.is_none_or(|b| b > 0);
    c.child(muted(words::copies_text(page.g.display_bytes)))
        .child(
            small_button(
                "Delete",
                Kind::Plain,
                any && page.g.running.is_none(),
                move || ask(true),
            )
            .test_id("images-delete"),
        )
}

/// Your images' footer.
pub fn images_footer(page: &Page, a: &Actions) -> View {
    match phase(page) {
        Phase::Making => {
            if let Some(f) = running_footer(
                page,
                a,
                "Making sandhill-imaging".into(),
                "making sandhill-imaging",
            ) {
                return f;
            }
        }
        Phase::Reading if page.g.running.is_some() => {
            if let Some(f) =
                running_footer(page, a, "Reading the images".into(), "reading the images")
            {
                return f;
            }
        }
        Phase::Reading | Phase::Looking => {
            return bar(
                Mark::Busy,
                "Getting ready to read the images".into(),
                vec![],
            );
        }
        Phase::Review => {
            let ready = matches!(&page.g.review, Some(Ok(r)) if r.tools.review.is_some())
                && (page.g.allow_node
                    || !matches!(&page.g.review, Some(Ok(r)) if r.scheduler.is_some()));
            let make = a.make.clone();
            let repair = matches!(&page.g.review, Some(Ok(r)) if r.tools.plan.state == ReadsToolsState::NeedsRepair);
            return plain_bar(
                format!(
                    "{} sandhill-imaging to read the images.",
                    if repair { "Repair" } else { "Make" }
                ),
                vec![
                    small_button(
                        if repair {
                            "Repair sandhill-imaging"
                        } else {
                            "Make sandhill-imaging"
                        },
                        Kind::Primary,
                        ready && !page.sending(),
                        move || make(),
                    )
                    .test_id("images-make"),
                ],
            );
        }
        Phase::Nothing => {
            let read = a.read.clone();
            return bar(
                Mark::No,
                "Nothing here can be read.".into(),
                vec![
                    small_button("Read Again", Kind::Plain, !page.sending(), move || read())
                        .test_id("guided-footer-read-again"),
                ],
            );
        }
        _ => {}
    }
    let confirmed = page.confirmed();
    let busy = page.sending() || page.g.running.is_some();
    let typed = page
        .g
        .draft
        .as_ref()
        .is_some_and(|d| !d.pixel.get_untracked().trim().is_empty());
    let pixel_missing = words::needs_pixel(page.imaging) && !typed;
    let read = a.read.clone();
    let read_again = small_button("Read Again", Kind::Plain, !busy, move || read())
        .test_id("guided-footer-read-again");
    if confirmed {
        // A name or role changed since the samples were confirmed: Continue
        // saves it first.
        let rows: Vec<_> = page
            .g
            .draft
            .as_ref()
            .map(|d| {
                d.rows
                    .iter()
                    .map(|r| (r.name, r.was.clone(), r.role_now, r.role))
                    .collect()
            })
            .unwrap_or_default();
        let changed = std::rc::Rc::new(move || {
            rows.iter().any(|(name, was, now, role)| {
                name.get_untracked().trim() != was || now.get_untracked() != *role
            })
        });
        let (open, confirm) = (a.open.clone(), a.confirm.clone());
        return bar(
            Mark::Ok,
            "Ready to continue".into(),
            vec![
                read_again,
                after_pixel(page, move |typed| {
                    let (open, confirm, changed) = (open.clone(), confirm.clone(), changed.clone());
                    small_button("Continue", Kind::Primary, !busy && typed, move || {
                        if changed() {
                            confirm(Some(sandhill_proto::GuidedStepId::Channels));
                        } else {
                            open(sandhill_proto::GuidedStepId::Channels);
                        }
                    })
                    .test_id("guided-continue")
                }),
            ],
        );
    }
    let confirm = a.confirm.clone();
    // Only display pictures: the page's two buttons decide first.
    let display = words::only_display(page.imaging);
    bar(
        Mark::Warn,
        if display {
            words::DISPLAY_CHOICE.into()
        } else if pixel_missing {
            "Type the pixel size to continue.".into()
        } else {
            "Confirm the samples to continue.".into()
        },
        vec![
            read_again,
            after_pixel(page, move |typed| {
                let confirm = confirm.clone();
                small_button(
                    "Confirm the Samples",
                    Kind::Primary,
                    !busy && typed && !display,
                    move || confirm(None),
                )
                .test_id("images-confirm")
            }),
            small_button("Continue", Kind::Plain, false, || {}).test_id("guided-continue"),
        ],
    )
}

/// Your images' line on the rail.
pub fn rail(page: &Page) -> String {
    match phase(page) {
        Phase::Making => "Making sandhill-imaging…".into(),
        Phase::Reading if page.g.running.is_some() => "Reading the files…".into(),
        _ => words::images_rail(page.imaging, page.confirmed()),
    }
}
