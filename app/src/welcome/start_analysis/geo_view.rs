//! The GEO stages as today's app draws them: find the study, choose the
//! samples and what to compare, the name and place, and the progress of a
//! download (`app/src/welcome/start_screen/start_analysis/geo.rs`).

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use sandhill_proto::{GEO_TITLE_GROUP, GeoAvailability, GeoProgress, GeoStage, GeoStudy};

use super::super::super::widgets::{self, Kind, Size, wp};
use super::super::super::{Welcome, host_label};
use super::*;
use crate::icons::icon;
use crate::look::{self, Palette};

// ---- Small pieces --------------------------------------------------------

/// A stage's heading.
pub(super) fn heading(title: &str) -> Text {
    text(title.to_string()).font_weight(FontWeight::SEMIBOLD)
}

/// A grey line of explanation (`look::settings_detail`).
pub(super) fn detail(s: impl Into<String>) -> Text {
    widgets::small(s, wp().muted)
}

/// A wrapping row of controls.
pub(super) fn row() -> View {
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(look::GAP_8))
}

/// A small labelled button (Kit's `.small()`), faded when unusable.
pub(super) fn small_button(label: &str, kind: Kind, on: bool, id: &str) -> View {
    widgets::enabled(widgets::button(label, None, kind, Size::Row), on).test_id(id)
}

/// A small button that opens a menu where it was pressed, with a caret.
pub(super) fn menu_button(
    label: &str,
    on: bool,
    id: &str,
    open: impl Fn(Point<Points>) + 'static,
) -> View {
    let p = wp();
    let b = widgets::button(label, None, Kind::Plain, Size::Row)
        .child(icon("chevron.down", look::icon_small, p.muted))
        .test_id(id)
        .on_press(move |ev: &PressEvent| open(ev.page_position));
    widgets::enabled(b, on)
}

/// A tick box with no words beside it, named for the screen reader.
pub(super) fn tick(on: bool, usable: bool, label: &str, change: impl Fn(bool) + 'static) -> View {
    let p = wp();
    let bx = view()
        .size(move || px(look::icon()))
        .flex_shrink_0()
        .rounded(px(4.0))
        .border_1()
        .items_center()
        .justify_center()
        .role(AccessibilityRole::Checkbox)
        .label(label.to_string());
    let bx = if on {
        bx.bg(p.accent).border_color(p.accent).child(icon(
            "check",
            look::icon_tick,
            look::primary_text(),
        ))
    } else {
        bx.border_color(p.ink(40.0))
    };
    if usable {
        // The focus ring when Tab brings the keyboard (Q1001).
        bx.focus_visible(look::focus_ring)
            .on_press(move || change(!on))
    } else {
        bx.opacity(0.5)
    }
}

/// A tick box with its words after it (Kit's checkbox).
pub(super) fn tick_with(
    on: bool,
    label: View,
    name: &str,
    change: impl Fn(bool) + 'static,
) -> View {
    view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_6))
        .role(AccessibilityRole::Checkbox)
        .label(name.to_string())
        .on_press(move || change(!on))
        .child(tick(on, true, name, |_| {}).on_press(|| {}))
        .child(label)
}

/// A pop-up menu's row, with a tick when it is the current choice.
pub(super) fn choice_item(label: &str, checked: bool, act: impl Fn() + 'static) -> View {
    let p = wp();
    view()
        .flex_row()
        .items_center()
        .min_h(move || px(look::row()))
        .px(px(look::GAP_8))
        .gap(px(look::GAP_6))
        .rounded(px(look::CONTROL_RADIUS))
        .role(AccessibilityRole::Menuitem)
        .label(label.to_string())
        .hover(move |s| s.bg(p.ink(look::ROW_HOVER)))
        .active(|s| s.opacity(0.8))
        .on_press(act)
        .child(
            view()
                .w(move || px(look::icon()))
                .flex_shrink_0()
                .child(checked.then(|| icon("check", look::icon, p.text))),
        )
        .child(widgets::line(label.to_string()))
}

/// A pop-up menu at `at`, scrolling when long.
pub(super) fn popup(w: &Welcome, at: Point<Points>, items: Vec<View>) -> AnyElement {
    let geo = w.geo;
    let escape = geo;
    on_key("escape", move |_| escape.menu.set(None));
    let mut list = view().gap(px(look::GAP_2));
    for item in items {
        list = list.child(item);
    }
    overlay()
        .anchor_point(move || at)
        .placement(Placement::Bottom)
        .align(Align::Start)
        .on_press_outside(move |_: &Point<Points>| geo.menu.set(None))
        .child(
            look::menu()
                .min_w(px(210.0))
                .max_w(px(520.0))
                .child(scroll().max_h(px(360.0)).child(list)),
        )
        .into_element()
}

/// Open GEO Page, in the browser.
pub(super) fn open_page_button(study: &GeoStudy) -> View {
    let url = study.url.clone();
    small_button("Open GEO Page", Kind::Plain, true, "geo-open-page")
        // The pointing hand: it opens a web page (Juanjose, 2026-12-08, Q962).
        .cursor_pointer()
        .on_press(move || {
            drop(open_url(url.clone()));
        })
}

/// Back, to an earlier stage or out of GEO.
pub(super) fn back_button(w: &Welcome, to: Stage, on: bool) -> View {
    let w = w.clone();
    small_button("Back", Kind::Plain, on, "geo-back").on_press(move || back(&w, to))
}

/// "lab isn't connected." with Connect for a server.
pub(super) fn connection(w: &Welcome, d: &GeoData) -> Option<View> {
    if d.job.is_some() || w.daemon(&d.host).is_some() {
        return None;
    }
    let p = wp();
    let row = row().child(widgets::small(
        format!("{} isn't connected.", host_label(&d.host)),
        p.muted,
    ));
    Some(if d.is_local() {
        row
    } else {
        row.child(super::super::super::devices::connection_button(
            w, &d.host, "Connect",
        ))
    })
}

// ---- The section ---------------------------------------------------------

/// The GEO stages, with the stage's problem under them and its menus.
pub(super) fn section(w: &Welcome) -> AnyElement {
    let geo = w.geo;
    let stage = geo.stage();
    // Drawn again as devices connect or go, which the stages show.
    w.machines.with(|_| ());
    let body = match stage {
        Stage::Off => return view().into_element(),
        Stage::Lookup => lookup_page(w),
        Stage::Authors => authors::authors_page(w),
        Stage::AuthorPreview => authors::preview_page(w),
        Stage::Samples => samples_page(w),
        Stage::Place => place_page(w),
    };
    let p = wp();
    let problem = geo.read(|d| d.problem.clone());
    let menus = {
        let w = w.clone();
        dynamic(move || {
            w.geo.menu.get().map(|menu| match menu {
                GeoMenu::Group(at) => group_menu(&w, at),
                GeoMenu::Sample(column, at) => authors::sample_menu(&w, column, at),
                GeoMenu::File(gsm, at) => authors::file_menu(&w, &gsm, at),
            })
        })
    };
    view()
        .w_full()
        .gap(px(look::GAP_12))
        .child(body)
        .child(problem.map(|problem| text(problem).text_color(p.err)))
        .child(menus)
        .into_element()
}

// ---- Find the study ------------------------------------------------------

fn device_picker(w: &Welcome, d: &GeoData) -> View {
    let hosts = w.hosts();
    let only_current = matches!(hosts.as_slice(), [host] if host == &d.host);
    let mut picker = row().gap(px(look::GAP_6)).child(text("Download on:"));
    if only_current {
        return picker.child(text(host_label(&d.host)));
    }
    for host in hosts {
        let selected = host == d.host;
        let w = w.clone();
        let id = format!("geo-device-{host}");
        picker = picker.child(
            small_button(
                &host_label(&host),
                if selected { Kind::Primary } else { Kind::Plain },
                !d.looking_up,
                &id,
            )
            .on_press(move || choose_host(&w, host.clone())),
        );
    }
    picker
}

fn lookup_page(w: &Welcome) -> View {
    let geo = w.geo;
    let p = wp();
    let (device, connection) = geo.read(|d| (device_picker(w, d), connection(w, d)));
    let submit = w.clone();
    let looking = geo;
    let field = widgets::field(geo.query, "GSE159851 or a GEO page address")
        .w(px(look::row() * 12.0))
        .max_w(relative(1.0))
        .readonly(move || looking.read(|d| d.looking_up))
        .label("GSE number or GEO page address".to_string())
        .test_id("geo-query")
        .on_submit(move |_: &str| lookup(&submit, None));
    let answer = {
        let w = w.clone();
        dynamic(move || {
            let query = geo.query.get();
            geo.read(|d| {
                let answer = d.current_lookup(&query);
                let study = answer.and_then(|a| a.as_ref().ok());
                let single_cell = study.is_some_and(|s| shows_single_cell(d, s));
                let ready = study.is_some_and(|study| {
                    if single_cell {
                        !study.tenx.is_empty()
                    } else {
                        matches!(study.availability, GeoAvailability::Ready { .. })
                    }
                });
                let authors = !single_cell
                    && study.is_some_and(|study| {
                        !study.author_files.is_empty()
                            && !matches!(study.availability, GeoAvailability::SuperSeries { .. })
                    });
                let failed = answer.is_some_and(Result::is_err);
                let connected = w.daemon(&d.host).is_some();
                let blank = query.trim().is_empty();
                let look_up = {
                    let w = w.clone();
                    small_button(
                        if d.looking_up {
                            "Looking Up…"
                        } else if failed {
                            "Try Again"
                        } else {
                            "Look Up"
                        },
                        Kind::Primary,
                        !d.looking_up && !blank && connected,
                        "geo-look-up",
                    )
                    .on_press(move || lookup(&w, None))
                };
                let found = answer.map(|answer| match answer {
                    Ok(study) => study_card(&w, d, study, single_cell).into_element(),
                    Err(problem) => text(problem.clone()).text_color(p.err).into_element(),
                });
                let mut actions = row().child(back_button(&w, Stage::Off, !d.looking_up));
                if ready {
                    let w = w.clone();
                    actions = actions.child(
                        small_button("Continue", Kind::Primary, true, "geo-choose-samples")
                            .on_press(move || continue_to_samples(&w)),
                    );
                }
                if authors {
                    let w = w.clone();
                    actions = actions.child(
                        small_button(
                            if ready {
                                "Use the Authors' File Instead"
                            } else {
                                "Choose the Authors' Files"
                            },
                            if ready { Kind::Plain } else { Kind::Primary },
                            true,
                            "geo-choose-authors",
                        )
                        .on_press(move || set_stage(&w, Stage::Authors)),
                    );
                }
                view()
                    .w_full()
                    .gap(px(look::GAP_8))
                    .child(row().child(look_up))
                    .child(found)
                    .child(actions)
            })
        })
    };
    view()
        .w_full()
        .gap(px(look::GAP_8))
        .child(heading("Find the study"))
        .child(device)
        .child(connection)
        .child(row().child(field))
        .child(answer)
}

/// "Work in: R / Python" on a single-cell study's card (drawn as
/// `geoCard`), built like "Download on:", with what the language needs on
/// the device under it.
fn work_in(w: &Welcome, d: &GeoData) -> View {
    let p = wp();
    let mut picker = row().gap(px(look::GAP_6)).child(text("Work in:"));
    for (language, id) in [
        (GuidedLanguage::R, "geo-language-r"),
        (GuidedLanguage::Python, "geo-language-python"),
    ] {
        let w = w.clone();
        picker = picker.child(
            small_button(
                language.label(),
                if d.language == language {
                    Kind::Primary
                } else {
                    Kind::Plain
                },
                true,
                id,
            )
            .on_press(move || choose_language(&w, language)),
        );
    }
    let line = match d.language {
        GuidedLanguage::R => Some((
            r_line(super::super::super::ready::r_single_cell_ready(w, &d.host)),
            p.muted,
        )),
        GuidedLanguage::Python => {
            super::super::super::ready::python_answer(w, &d.host).map(|answer| {
                let (line, tone) = super::super::super::ready::python_line(&answer);
                (
                    line,
                    match tone {
                        super::super::super::ready::Tone::Muted => p.muted,
                        super::super::super::ready::Tone::Warn => p.warn,
                    },
                )
            })
        }
    };
    view()
        .gap(px(look::GAP_6))
        .test_id("geo-work-in")
        .child(picker)
        .child(line.map(|(line, color)| widgets::small(line, color).test_id("geo-language-line")))
}

/// R's line under the Work in row: what it runs, and "Ready." when the
/// device's R has the single-cell packages.
pub(super) fn r_line(ready: bool) -> String {
    let mut line = String::from("R runs with Seurat and scop.");
    if ready {
        line.push_str(" Ready.");
    }
    line
}

/// What GEO said of the study: its title, organism and summary, what
/// Sandhill can use, the language for 10x files, and the switch between
/// single-cell and bulk (last on a single-cell study, as drawn).
fn study_card(w: &Welcome, d: &GeoData, study: &GeoStudy, single_cell: bool) -> View {
    let p = wp();
    let mut card = view()
        .w_full()
        .gap(px(look::GAP_6))
        .p(px(look::PANE_PAD_X))
        .rounded(px(look::RADIUS))
        .border_1()
        .border_color(crate::welcome::widgets::box_line())
        .test_id("geo-study")
        .child(heading(&format!("{}: {}", study.accession, study.title)));
    if !study.organism.is_empty() {
        card = card.child(text(study.organism.clone()).text_color(p.muted));
    }
    if !study.summary.is_empty() {
        card = card.child(text(excerpt(&study.summary)).text_color(p.muted));
    }
    let switch = (!matches!(study.availability, GeoAvailability::SuperSeries { .. })).then(|| {
        let w = w.clone();
        row().child(
            small_button(
                if single_cell {
                    "Analyse as bulk"
                } else {
                    "Analyse as single-cell"
                },
                Kind::Plain,
                true,
                "geo-switch-kind",
            )
            .on_press(move || switch_kind(&w, single_cell)),
        )
    });
    if single_cell {
        card = card.child(text(study_tenx_summary(study)));
        if study.tenx.is_empty() {
            for file in &study.whole_study_files {
                card = card.child(detail(format!("{} ({})", file.name, size_text(file.bytes))));
            }
            card = card
                .child(text(
                    "The guided single-cell analysis needs one 10x output per sample for now.",
                ))
                .child(row().child(open_page_button(study)));
        } else {
            card = card.child(work_in(w, d));
        }
        return card.child(switch);
    }
    card = card.child(switch);
    match &study.availability {
        GeoAvailability::Ready { genome } => card.child(text(format!(
            "Ready counts from GEO: {} {} ({genome}).",
            study.samples.len(),
            if study.samples.len() == 1 {
                "sample"
            } else {
                "samples"
            },
        ))),
        GeoAvailability::NoCounts => card
            .child(text(if study.author_files.is_empty() {
                "GEO has no ready counts for this study, and no authors' files that look like counts."
            } else {
                "GEO has no ready counts for this study. You can try the authors' own files."
            }))
            .child(row().child(open_page_button(study))),
        GeoAvailability::SuperSeries { parts } => {
            let mut card = card.child(text(
                "This is a group of studies (a SuperSeries). Choose one:",
            ));
            for part in parts {
                let w = w.clone();
                let query = part.clone();
                card = card.child(
                    row().child(text(part.clone())).child(
                        small_button(
                            "Look Up",
                            Kind::Plain,
                            true,
                            &format!("geo-look-up-{part}"),
                        )
                        .on_press(move || lookup(&w, Some(&query))),
                    ),
                );
            }
            card
        }
    }
}

// ---- Choose samples ------------------------------------------------------

/// The CSS font the table's text is measured in.
fn font(bold: bool) -> String {
    format!(
        "{}{}px system-ui",
        if bold { "600 " } else { "" },
        look::small()
    )
}

/// The table's column widths: Keep, Title, GSM, each label, then Download
/// for single-cell, each its widest text and the padding.
fn measure_table(d: &mut GeoData) {
    let size = look::small();
    if d.width_size == size && !d.widths.is_empty() {
        return;
    }
    let (regular, bold) = (font(false), font(true));
    let measure = |text: &str, header: bool| -> f32 {
        let f = if header { &bold } else { &regular };
        text.lines()
            .map(|line| measure_text(f, line).0)
            .fold(0.0, f32::max)
            .ceil()
            + 2.0 * look::GAP_8
    };
    let column = |label: &str, cells: &mut dyn Iterator<Item = &str>| -> f32 {
        cells.fold(measure(label, true), |width, text| {
            width.max(measure(text, false))
        })
    };
    let mut widths = vec![measure("Keep", true)];
    widths.push(column(
        "Title",
        &mut d.sample_rows().map(|s| s.title.as_str()),
    ));
    widths.push(column("GSM", &mut d.sample_rows().map(|s| s.gsm.as_str())));
    for label in &d.labels {
        widths.push(column(
            label,
            &mut d
                .sample_rows()
                .filter_map(|s| s.characteristics.get(label).map(String::as_str)),
        ));
    }
    if let (Some(study), SampleSource::Tenx(rows)) = (d.study(), &d.source) {
        widths.push(
            rows.iter()
                .fold(measure(DOWNLOAD_COLUMN, true), |width, row| {
                    width.max(measure(&row.download_text(study), false))
                }),
        );
    }
    d.widths = widths;
    d.width_size = size;
}

fn samples_page(w: &Welcome) -> View {
    let geo = w.geo;
    if geo.peek(|d| d.width_size != look::small() || d.widths.is_empty()) {
        geo.data.with(measure_table);
    }
    geo.read(|d| {
        let Some(study) = d.study() else {
            return view().child(row().child(back_button(w, Stage::Lookup, true)));
        };
        let p = wp();
        let kept = d.n_kept();
        let back_to = match d.source {
            SampleSource::Ready | SampleSource::Tenx(_) => Stage::Lookup,
            SampleSource::Authors(_) => Stage::AuthorPreview,
        };
        let names = d.names();
        let continue_button = {
            let w = w.clone();
            small_button(
                "Continue",
                Kind::Primary,
                d.samples_ready(),
                "geo-name-and-place",
            )
            .on_press(move || to_place(&w))
        };
        view()
            .w_full()
            .gap(px(look::GAP_8))
            .child(heading("Choose samples"))
            .child(
                text(format!(
                    "{kept} of {} samples kept for {}.",
                    d.kept.len(),
                    study.accession
                ))
                .text_color(p.muted),
            )
            .child(sample_table(w, d, study, &names))
            .child(
                d.source
                    .is_tenx()
                    .then(|| download_detail(d, &d.kept_download())),
            )
            .child(comparison_section(w, d, &names))
            .child(study.biosample_unavailable.then(|| {
                detail("Couldn't read SRA's sample details, so the groups use GEO's labels.")
            }))
            .child(
                row()
                    .child(back_button(w, back_to, true))
                    .child(continue_button),
            )
    })
}

fn sample_cell(width: f32) -> View {
    view()
        .w(px(width))
        .flex_none()
        .h_full()
        .justify_center()
        .px(px(look::GAP_8))
        .overflow_hidden()
}

fn cell_text(s: impl Into<String>) -> Text {
    widgets::line(s).text_size(move || px(look::small()))
}

/// Keep, Title, GSM, [Download], [Group], then every label; the rows
/// scroll after about eight and the table sideways through the labels.
fn sample_table(w: &Welcome, d: &GeoData, study: &GeoStudy, names: &HashMap<&str, &str>) -> View {
    let p = wp();
    let group = d.group.as_deref();
    let widths = &d.widths;
    let n_labels = d.labels.len();
    let group_width = group.map(|label| {
        let index = d.labels.iter().position(|value| value == label);
        // The names can only shorten the label's values (or the title).
        widths[index.map_or(1, |index| index + 3)].max(look::row() * 2.0)
    });
    let download = match &d.source {
        SampleSource::Tenx(rows) => widths.get(3 + n_labels).map(|&w| (w, rows)),
        _ => None,
    };
    let width = widths.iter().sum::<f32>() + group_width.unwrap_or_default();
    let line = || {
        view()
            .flex_row()
            .flex_none()
            .h(move || px(look::row()))
            .border_b_1()
            .border_b_color(crate::welcome::widgets::box_line())
    };
    let mut header = line()
        .bg(p.ink(look::ROW_HOVER))
        .child(sample_cell(widths[0]).child(cell_text("Keep").font_weight(FontWeight::SEMIBOLD)))
        .child(sample_cell(widths[1]).child(cell_text("Title").font_weight(FontWeight::SEMIBOLD)))
        .child(sample_cell(widths[2]).child(cell_text("GSM").font_weight(FontWeight::SEMIBOLD)));
    if let Some((w, _)) = download {
        header = header.child(
            sample_cell(w).child(cell_text(DOWNLOAD_COLUMN).font_weight(FontWeight::SEMIBOLD)),
        );
    }
    if let Some(w) = group_width {
        header = header
            .child(sample_cell(w).child(cell_text("Group").font_weight(FontWeight::SEMIBOLD)));
    }
    for (label, &w) in d.labels.iter().zip(&widths[3..3 + n_labels]) {
        header = header.child(
            sample_cell(w).child(cell_text(label.clone()).font_weight(FontWeight::SEMIBOLD)),
        );
    }
    let mut body = view();
    for (ix, sample) in d.sample_rows().enumerate() {
        let usable = d.source.can_keep(ix);
        let geo = w.geo;
        let mut r = line();
        if ix % 2 == 1 {
            r = r.bg(p.ink(look::ROW_HOVER / 2.0));
        }
        let muted = !usable;
        let colour = if muted { p.muted } else { p.text };
        r = r
            .child(
                sample_cell(widths[0]).child(
                    tick(
                        usable && d.kept[ix],
                        usable,
                        &format!("Keep {}", sample.gsm),
                        move |on| geo.write(|d| d.keep_sample(ix, on)),
                    )
                    .test_id(&format!("geo-keep-{}", sample.gsm)),
                ),
            )
            .child(sample_cell(widths[1]).child(cell_text(sample.title.clone()).text_color(colour)))
            .child(sample_cell(widths[2]).child(cell_text(sample.gsm.clone()).text_color(p.muted)));
        if let Some((w, rows)) = download {
            r =
                r.child(sample_cell(w).child(
                    cell_text(rows[ix].download_text(study).into_owned()).text_color(colour),
                ));
        }
        if let Some(w) = group_width {
            let name = group
                .filter(|_| d.kept[ix])
                .and_then(|label| sample.group_value(label))
                .map(|value| names.get(value).copied().unwrap_or(value));
            r = r.child(
                sample_cell(w).child(name.map(|n| cell_text(n.to_owned()).text_color(colour))),
            );
        }
        for (label, &w) in d.labels.iter().zip(&widths[3..3 + n_labels]) {
            r = r.child(
                sample_cell(w).child(
                    sample
                        .characteristics
                        .get(label)
                        .map(|v| cell_text(v.clone()).text_color(colour)),
                ),
            );
        }
        body = body.child(r);
    }
    view()
        .flex_none()
        .w_full()
        .max_w(px(width + 2.0))
        .rounded(px(look::CONTROL_RADIUS))
        .border_1()
        .border_color(crate::welcome::widgets::box_line())
        .overflow_hidden()
        .test_id("geo-samples")
        .child(
            scroll().horizontal().child(
                view().w(px(width)).child(header).child(
                    scroll()
                        .max_h(px(look::row() * VISIBLE_SAMPLE_ROWS as f32))
                        .child(body),
                ),
            ),
        )
}

/// "What to compare": Compare (a label, None or Combine Labels…) with its
/// sentence, and Also use's ticks, or the labels to combine.
fn comparison_section(w: &Welcome, d: &GeoData, names: &HashMap<&str, &str>) -> View {
    let p = wp();
    let combining = d.combine.is_some();
    let compared = d.compared_factor(names);
    let sentence = if let Some(factor) = compared.as_ref() {
        compare_detail(factor)
            .unwrap_or_else(|| "No kept samples have values for all the ticked labels.".into())
    } else if combining {
        "Tick at least two labels to combine.".into()
    } else {
        "You can make the groups in Your samples.".into()
    };
    let current = compared
        .as_ref()
        .map_or(if combining { "Combined" } else { "None" }, |factor| {
            factor.name.as_str()
        });
    let group = d.group.as_deref();
    let checked_labels = d.combine.as_ref().unwrap_or(&d.also_use);
    let mut options = Vec::new();
    for label in d.labels.iter().filter(|label| {
        (combining || (!d.source.is_tenx() && group.is_some()))
            && *label != GEO_TITLE_GROUP
            && group != Some(label.as_str())
            && geo_group_values_vary(d.kept_samples(), label)
    }) {
        let checked = checked_labels.contains(label);
        let mut words = row().gap(px(look::GAP_4)).child(text(label.clone()));
        if !combining {
            let mut seen = HashSet::new();
            let values = d
                .kept_samples()
                .filter_map(|sample| sample.group_value(label))
                .filter(|&value| seen.insert(value))
                .collect::<Vec<_>>()
                .join(", ");
            words = words.child(detail(format!("({values})")));
        }
        let geo = w.geo;
        let name = label.clone();
        let id = format!(
            "{}-{label}",
            if combining {
                "geo-combine-label"
            } else {
                "geo-also-use"
            }
        );
        options.push(
            tick_with(checked, words, label, move |on| {
                geo.write(|d| d.tick_label(&name, on))
            })
            .test_id(&id),
        );
    }
    let geo = w.geo;
    let compare = view()
        .gap(px(look::GAP_4))
        .child(row().child(text("Compare:")).child(menu_button(
            current,
            true,
            "geo-group",
            move |at| geo.menu.set(Some(GeoMenu::Group(at))),
        )));
    let section = view()
        .w_full()
        .gap(px(look::GAP_8))
        .child(heading("What to compare"));
    if combining {
        let mut compare = compare;
        for option in options {
            compare = compare.child(option);
        }
        return section.child(compare.child(detail(sentence).test_id("geo-compare-detail")));
    }
    let mut section = section.child(compare.child(detail(sentence).test_id("geo-compare-detail")));
    if !options.is_empty() {
        let mut also = view().gap(px(look::GAP_4)).child(text("Also use:"));
        for option in options {
            also = also.child(option);
        }
        section = section.child(also.child(detail(
            "A ticked label becomes a second factor: Find changed genes can then \
             compare within each of its values, take it into account, or test \
             whether the change differs between them. You can add factors later \
             in Your samples too.",
        )));
    }
    let _ = p;
    section
}

/// Compare's menu: None, each label that makes groups, then Combine Labels….
fn group_menu(w: &Welcome, at: Point<Points>) -> AnyElement {
    let geo = w.geo;
    let items = geo.peek(|d| {
        let groups = d.groups();
        let combining = d.combine.is_some();
        let mut items: Vec<View> = std::iter::once(None)
            .chain(groups.choices.into_iter().map(Some))
            .map(|label| {
                let selected = !combining && d.group.as_deref() == label;
                let value = label.map(str::to_owned);
                choice_item(label.unwrap_or("None"), selected, move || {
                    geo.menu.set(None);
                    geo.write(|d| d.choose_group(value.clone()));
                })
                .test_id(&format!("geo-group-{}", label.unwrap_or("none")))
            })
            .collect();
        items.push(
            choice_item("Combine Labels…", combining, move || {
                geo.menu.set(None);
                geo.write(GeoData::start_combining);
            })
            .test_id("geo-group-combine"),
        );
        items
    });
    popup(w, at, items)
}

// ---- Name and place ------------------------------------------------------

/// "Download: 2.4 GB for 8 samples. Free on This Mac: 120 GB."
fn download_detail(d: &GeoData, download: &DownloadSize) -> Text {
    let kept = d.n_kept();
    let samples = if kept == 1 { "sample" } else { "samples" };
    let mut text = format!("Download: {} for {kept} {samples}.", download.text());
    if d.parent.is_some() {
        let host = host_label(&d.host);
        if d.disk_check.is_some() {
            let _ = write!(text, " Checking free space on {host}…");
        } else {
            let free = d
                .disk
                .as_ref()
                .map_or(Cow::Borrowed("unavailable"), |disk| {
                    Cow::Owned(crate::units::file_size(disk.available))
                });
            let _ = write!(text, " Free on {host}: {free}.");
        }
    }
    detail(text)
}

fn place_page(w: &Welcome) -> View {
    let geo = w.geo;
    geo.read(|d| {
        let p = wp();
        let creating = d.job.is_some();
        let connected = w.daemon(&d.host).is_some();
        let authors = matches!(d.source, SampleSource::Authors(_));
        let download = d.source.is_tenx().then(|| d.kept_download());
        let low_space = download
            .as_ref()
            .is_some_and(|download| d.too_little_space(download));
        let name = widgets::field(geo.name, "")
            .w(px(look::row() * 14.0))
            .max_w(relative(1.0))
            .readonly(creating)
            .label("Analysis name".to_string())
            .test_id("geo-name");
        let change = {
            let w = w.clone();
            small_button(
                "Change…",
                Kind::Plain,
                !creating && connected,
                "geo-change-parent",
            )
            .on_press(move || choose_parent(&w))
        };
        let mut page = view()
            .w_full()
            .gap(px(look::GAP_8))
            .child(heading("Name and place"))
            .child(detail(if authors {
                "Sandhill saves the matched counts and GEO sample information in data/."
            } else {
                "Sandhill downloads the GEO files into data/ in the new analysis folder."
            }))
            .child(text(format!("Device: {}", host_label(&d.host))))
            .child(connection(w, d))
            .child(row().child(text("Name")).child(name))
            .child(
                row()
                    .child(text("Goes in"))
                    .child(
                        widgets::line(
                            d.parent
                                .clone()
                                .unwrap_or_else(|| "No folder chosen".into()),
                        )
                        .text_color(if d.parent.is_some() { p.text } else { p.muted })
                        .test_id("geo-parent"),
                    )
                    .child(change),
            )
            .child(
                download
                    .as_ref()
                    .map(|download| download_detail(d, download)),
            )
            .child(low_space.then(|| text(LOW_SPACE).text_color(p.err)))
            .child(d.job.as_ref().map(|job| progress(w, job)));
        if !creating {
            let disabled = !connected || d.parent.is_none() || d.disk_check.is_some() || low_space;
            let create_button = {
                let w = w.clone();
                dynamic(move || {
                    let blank = w.geo.name.with(|n| n.trim().is_empty());
                    let w = w.clone();
                    small_button("Create", Kind::Primary, !disabled && !blank, "geo-create")
                        .on_press(move || create(&w))
                })
            };
            page = page
                .child(d.cancelled.then(|| {
                    detail(if authors {
                        "Creation cancelled."
                    } else {
                        "Download cancelled."
                    })
                }))
                .child(
                    row()
                        .child(back_button(w, Stage::Samples, true))
                        .child(create_button),
                );
        }
        page
    })
}

// ---- Progress ------------------------------------------------------------

/// What a job is doing, a bar when its size is known, and Cancel.
pub(super) fn progress(w: &Welcome, job: &Job) -> View {
    let p = wp();
    let stage = match job.progress.as_ref().map(|p| &p.stage) {
        None | Some(GeoStage::LookingUp) => "Checking GEO",
        Some(GeoStage::Counts) => "Downloading counts",
        Some(GeoStage::Matrix) => "Downloading sample information",
        Some(GeoStage::Annotation) => "Downloading gene annotation",
        Some(GeoStage::Reading) => "Reading the authors' counts",
        Some(GeoStage::Files) => "Downloading file",
        Some(GeoStage::Creating) => "Creating the analysis",
    };
    let stage = match job.progress {
        Some(GeoProgress {
            stage: GeoStage::Files,
            file: Some([file, count]),
            ..
        }) => format!("{stage} {file} of {count}…"),
        _ => format!("{stage}…"),
    };
    let mut r = row()
        .test_id("geo-progress")
        .child(text(stage).text_color(p.muted));
    if let Some(progress) = job.progress.as_ref() {
        if let Some(total) = progress.total.filter(|&total| total > 0) {
            let share = (progress.done as f32 / total as f32).clamp(0.0, 1.0);
            let percent = share * 100.0;
            let words = if progress.stage == GeoStage::Files {
                format!(
                    "{} of {} ({percent:.0}%)",
                    crate::units::file_size(progress.done),
                    crate::units::file_size(total)
                )
            } else {
                format!("{percent:.0}%")
            };
            r = r.child(bar(share, &p)).child(detail(words));
        } else if progress.done > 0 {
            r = r.child(detail(crate::units::file_size(progress.done)));
        }
    }
    let w = w.clone();
    r.child(
        // A progress reply confirms the device has the task.
        small_button(
            if job.cancelling {
                "Cancelling…"
            } else {
                "Cancel"
            },
            Kind::Plain,
            !job.cancelling && job.progress.is_some(),
            "geo-cancel",
        )
        .on_press(move || cancel(&w)),
    )
}

fn bar(share: f32, p: &Palette) -> View {
    view()
        .w(px(look::row() * 5.0))
        .h(px(look::GAP_4))
        .rounded_full()
        .overflow_hidden()
        .bg(p.ink(look::ROW_HOVER))
        .child(
            view()
                .h_full()
                .w(relative(share))
                .rounded_full()
                .bg(p.accent),
        )
}
