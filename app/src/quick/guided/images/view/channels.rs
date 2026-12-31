//! Channels (drawn as `c-page`, `c-nd2`): one row per channel with the
//! file's name for it, its light, a colour, the marker typed and its use;
//! the settings read from the files, a range where fields differ and
//! unknown where a file lacks one; and a small view of a field in the
//! colours chosen, with Open in a Tab (question 488).

use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_proto::{
    CellCompartment, GuidedStatus, GuidedStepId, ImageChannelUse, ImageField, ImageRole,
};

use super::super::areas::{AreaChoice, AreaPick};
use super::super::areas_run::resolved;
use super::super::cells::Measure;
use super::super::run::template;
use super::super::words::number;
use super::super::{ChannelRow, facts, usable, words};
use super::{
    Act, Actions, COLOURS, Mark, Page, SWATCH, WIDE, bar, cell, cell_text, data_colour, dropped,
    face_width, mark_line, muted, swatch,
};
use crate::look;
use crate::quick::guided::copying::{copied, typed};
use crate::quick::guided::fitted::{self, Fitted, Held, col, headed, said, strong, tinted};
use crate::quick::guided::reads::view::{table_box, table_row, title};
use crate::quick::guided::view::{column, prose, row, t};
use crate::quick::view::{field, gp, line, small_button};
use crate::welcome::widgets::Kind;

/// The draft differs from what the record has.
pub fn changed(page: &Page) -> bool {
    let Some(rows) = page.g.channels.as_ref() else {
        return false;
    };
    let map = &page.imaging.channel_map;
    rows.len() != map.len()
        || rows.iter().zip(map).any(|(row, m)| {
            row.marker.get_untracked().trim() != m.marker.trim()
                || row.use_as != m.use_as
                || row.colour != m.colour
        })
}

/// Cells are found for these choices: not where only areas are measured.
fn finds_cells(page: &Page, rows: &[ChannelRow]) -> bool {
    let areas = area_choices(page, rows);
    let mut markers = rows
        .iter()
        .enumerate()
        .filter(|(_, r)| r.use_as == ImageChannelUse::Marker);
    let counted =
        |(ix, r): (usize, &ChannelRow)| measure_of(page, ix).resolved(&r.marker.get()).0.is_some();
    markers.clone().any(counted) || !markers.any(|(ix, _)| areas[ix].0.any())
}

/// A row's cells as Measure has them now.
fn measure_of(page: &Page, ix: usize) -> Measure {
    page.g
        .cells
        .measure
        .as_ref()
        .and_then(|m| m.get(ix))
        .copied()
        .unwrap_or(Measure::Guess)
}

fn nuclei_marker(rows: &[ChannelRow]) -> Option<String> {
    rows.iter()
        .find(|r| r.use_as == ImageChannelUse::Nuclei)
        .map(|r| r.marker.get())
}

pub fn channels_body(page: &Page, a: &Actions) -> View {
    let p = gp();
    let mut body = column()
        .gap(px(look::GAP_8))
        .child(title("Channels"))
        .child(prose(words::CHANNELS_EXPLAINED));
    if let Some(error) = &page.g.error {
        body = body.child(line(error.clone(), p.err).max_w(px(WIDE)));
    }
    let Some(rows) = page.g.channels.as_ref() else {
        return body.child(muted("Your images reads the channels first."));
    };
    let Some(template) = template(page.imaging) else {
        return body.child(muted("Your images reads the channels first."));
    };
    if template.dab() {
        return column().gap(px(look::GAP_8)).child(title("DAB and haematoxylin"))
.child(prose("Blue marks nuclei. Brown shows DAB. Look for dark brown nuclei and check the stains against the original before continuing."))
.child(muted("In the image viewer, turn off Red, Green and Blue to see the separated stains. Select Haematoxylin or DAB to inspect one at a time. The display does not change the counts."))
.child(mini(page,a,template)).children(page.g.error.clone().map(|e|line(e,p.err)));
    }
    body = body.child(match words::same_channels(page.imaging) {
        Some(_) => mark_line(
            Mark::Ok,
            format!(
                "Every field has these {} in the same order, matched by name and wavelength.",
                words::n(template.channels.len(), "channel", "channels")
            ),
            false,
        ),
        None => mark_line(
            Mark::Warn,
            "The fields don’t all have the same channels. Continue says which fields need their channels named.",
            true,
        ),
    });
    let (ok, nuclei) = words::nuclei_line(nuclei_marker(rows).as_deref(), finds_cells(page, rows));
    body = body.child(mark_line(
        if ok { Mark::Ok } else { Mark::Warn },
        nuclei,
        !ok,
    ));
    let left = column()
        .gap(px(look::GAP_8))
        .min_w(px(0.0))
        .flex_shrink(1.0)
        .children(used_line(a, rows))
        .child(channel_table(page, a, rows, template))
        .child(
            muted(words::measure_note(
                page.g.cells.settings.growth_um,
                &page.g.areas.settings,
            ))
            .max_w(px(WIDE)),
        )
        .child(muted(guess_note(page, rows)).max_w(px(WIDE)))
        .child(t("Settings read from the files").font_weight(FontWeight::MEDIUM))
        .child(settings_table(page, rows))
        .child(muted(words::SETTINGS_NOTE).max_w(px(520.0)));
    body.child(
        view()
            .flex_row()
            .flex_wrap()
            .items_start()
            .gap(px(look::GAP_12 + look::GAP_4))
            .child(left)
            .child(mini(page, a, template)),
    )
}

/// Channels at which the used count and Mark All Not Used are shown, and
/// past which most not-used rows fold (`thy-channels`).
const MANY: usize = 6;
const FOLD: usize = 12;
const FOLD_KEEP: usize = 5;

/// "Used: 3 of 44", with Mark All Not Used, for a file with many
/// channels: the others stay in the file, untouched, and get no display
/// copies.
fn used_line(a: &Actions, rows: &[ChannelRow]) -> Option<View> {
    if rows.len() <= MANY {
        return None;
    }
    let used = rows
        .iter()
        .filter(|r| r.use_as != ImageChannelUse::NotUsed)
        .count();
    let set = a.channel_use.clone();
    let n = rows.len();
    Some(
        row()
            .gap(px(look::GAP_8))
            .max_w(px(WIDE))
            .child(
                t(format!("Used: {used} of {n}"))
                    .font_weight(FontWeight::SEMIBOLD)
                    .test_id("channels-used"),
            )
            .child(view().flex_1())
            .child(
                small_button("Mark All Not Used", Kind::Plain, used > 0, move || {
                    batch(|| {
                        for ix in 0..n {
                            set(ix, ImageChannelUse::NotUsed);
                        }
                    })
                })
                .test_id("channels-none-used"),
            ),
    )
}

/// Rows shown: every used row, and with many not used, the first few of
/// them and how many more are folded.
fn shown_rows(off: &[bool], all: bool) -> (Vec<usize>, usize) {
    let unused = off.iter().filter(|o| **o).count();
    if all || off.len() <= FOLD || unused <= FOLD_KEEP {
        return ((0..off.len()).collect(), 0);
    }
    let mut kept = 0;
    let shown = (0..off.len())
        .filter(|ix| {
            if !off[*ix] {
                return true;
            }
            kept += 1;
            kept <= FOLD_KEEP
        })
        .collect();
    (shown, unused - FOLD_KEEP)
}

/// The small view: a field in the colours chosen, with Open in a Tab.
fn mini(page: &Page, a: &Actions, field: &ImageField) -> View {
    let p = gp();
    let at = page
        .imaging
        .fields
        .iter()
        .filter(|f| f.sample == field.sample && f.role == field.role)
        .position(|f| f.id == field.id)
        .unwrap_or(0)
        + 1;
    let (open, id) = (a.open_field.clone(), field.id.clone());
    column()
        .gap(px(look::GAP_4))
        .flex_none()
        .child((a.picture)(field.id.clone(), 210.0, None))
        .child(
            row()
                .gap(px(look::GAP_4))
                .child(t(format!("{} · field {at}", field.sample)))
                .child(line("· projection", p.muted)),
        )
        .child(
            small_button("Open in a Tab", Kind::Plain, true, move || open(id.clone()))
                .test_id("channels-open-tab"),
        )
}

/// Each row's areas and vessels now, and whether each is a guess.
fn area_choices(page: &Page, rows: &[ChannelRow]) -> Vec<(AreaChoice, bool)> {
    let picks = page.g.areas.picks.clone().unwrap_or_default();
    let resolved = resolved(rows, &picks, page.g.areas.suggested.as_ref());
    resolved
        .into_iter()
        .enumerate()
        .map(|(i, c)| {
            let guess = picks.get(i).is_none_or(|p| *p == AreaPick::Guess);
            (c, guess)
        })
        .collect()
}

/// A row's Measure: one menu with ticks for cells, area, vessels and
/// coverage (question 532); a guess from the marker's name is marked
/// Guess (questions 502 and 533).
fn measure_cell(
    page: &Page,
    a: &Actions,
    ix: usize,
    r: &ChannelRow,
    rows: &[ChannelRow],
    areas: &[(AreaChoice, bool)],
) -> Held {
    match r.use_as {
        ImageChannelUse::Nuclei => {
            return fitted::muted(words::nuclei_for(finds_cells(page, rows)));
        }
        ImageChannelUse::Marker => {}
        _ => return fitted::muted("—"),
    }
    let m = measure_of(page, ix);
    let (now, guess) = m.resolved(&r.marker.get());
    let (area, area_guess) = areas.get(ix).copied().unwrap_or_default();
    let pick = a.cells.with(move |wb, c| wb.images_measure(ix, c));
    let set = a
        .cells
        .with(move |wb, c: AreaChoice| wb.images_area_pick(ix, c));
    let header = |s: &str| MenuEntry::Header(s.to_string());
    let cells = |label: &str, c: Option<CellCompartment>| {
        let pick = pick.clone();
        MenuEntry::Item(label.to_string(), now == c, Rc::new(move || pick(c)) as Act)
    };
    let choose = |label: String, on: bool, c: AreaChoice| {
        let set = set.clone();
        MenuEntry::Item(label, on, Rc::new(move || set(c)) as Act)
    };
    let ring = number(page.g.areas.settings.ring_um, 1);
    let mut menu = vec![
        header("Positive cells"),
        cells("Whole cell", Some(CellCompartment::WholeCell)),
        cells("Nucleus only", Some(CellCompartment::Nucleus)),
        cells("Not counted", None),
        MenuEntry::Separator,
        header("Positive area"),
        choose(
            "The share of tissue above the line".into(),
            area.area || area.vessels,
            if area.area || area.vessels {
                AreaChoice::default()
            } else {
                AreaChoice { area: true, ..area }
            },
        ),
        MenuEntry::Separator,
        header("Vessels"),
        choose(
            "Each positive piece a vessel".into(),
            area.vessels,
            if area.vessels {
                AreaChoice {
                    vessels: false,
                    coverage: None,
                    ..area
                }
            } else {
                AreaChoice {
                    area: true,
                    vessels: true,
                    ..area
                }
            },
        ),
    ];
    for (j, other) in rows.iter().enumerate() {
        if j == ix || other.use_as != ImageChannelUse::Marker {
            continue;
        }
        let name = other.marker.get();
        let name = if name.trim().is_empty() {
            format!("channel {}", j + 1)
        } else {
            name.trim().to_string()
        };
        menu.push(choose(
            format!("Covered by {name}, ring {ring} µm"),
            area.vessels && area.coverage == Some(j as u32),
            AreaChoice {
                area: true,
                vessels: true,
                coverage: Some(j as u32),
            },
        ));
    }
    menu.push(choose(
        "No coverage marker".into(),
        area.vessels && area.coverage.is_none(),
        AreaChoice {
            area: true,
            vessels: true,
            coverage: None,
        },
    ));
    let summary = words::measure_summary(now, area.area, area.vessels);
    let width = face_width([summary.as_str()]).max(186.0);
    let face = menu_face(&summary, width, &format!("channels-measure-{ix}"), menu);
    let mut cell = vec![Held::new(face, width)];
    let shows_guess = (guess && now == Some(CellCompartment::Nucleus))
        || (area_guess && (area.area || area.vessels));
    if shows_guess {
        cell.push(guessed());
    }
    Held::line(cell)
}

/// One line of a menu with headers: a faint header, a ticked item or a
/// separator.
pub enum MenuEntry {
    Header(String),
    Item(String, bool, Act),
    Separator,
}

/// A dropdown's face whose menu has headers (Measure's).
fn menu_face(value: &str, width: f32, id: &str, items: Vec<MenuEntry>) -> View {
    use nsh_core::element::desktop::{MenuItem, popup_menu};
    let p = gp();
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .flex_none()
        .w(px(width))
        .h(move || px(look::control_row()))
        .px(px(look::GAP_6))
        .gap(px(look::GAP_4))
        .rounded(px(look::CONTROL_RADIUS))
        .border(px(look::HAIRLINE))
        .border_color(p.line)
        .bg(look::liquid::field_fill(p.bg))
        .role(AccessibilityRole::Button)
        .label(value.to_string())
        .test_id(id)
        .on_press(move || {
            let menu = items
                .iter()
                .map(|item| match item {
                    MenuEntry::Header(label) => MenuItem::new(label.clone()).disabled(true),
                    MenuEntry::Item(label, on, act) => {
                        let act = act.clone();
                        MenuItem::new(label.clone())
                            .checked(*on)
                            .on_select(move || act())
                    }
                    MenuEntry::Separator => MenuItem::separator(),
                })
                .collect();
            drop(popup_menu(menu));
        })
        .child(
            t(value.to_string())
                .number_of_lines(1)
                .text_overflow(nsh_core::EllipsizeMode::Tail)
                .flex_1()
                .min_w(px(0.0)),
        )
        .child(crate::icons::icon("chevron.down", look::icon_tick, p.muted))
}

/// [`guess_tag`] in a table's cell.
pub fn guessed() -> Held {
    let face = look::columns::Face::sized(look::caption()).weight(600);
    Held::new(guess_tag(), face.width("Guess").ceil() + 2.0 * look::GAP_4)
}

/// The small "Guess" capsule beside a guessed choice.
pub fn guess_tag() -> View {
    let p = gp();
    view()
        .px(px(look::GAP_4))
        .rounded(px(look::CONTROL_RADIUS))
        .bg(p.ink(look::ROW_HOVER))
        .test_id("channels-guess")
        .child(
            text("Guess")
                .select_none()
                .text_size(move || px(look::caption()))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.muted),
        )
}

fn channel_table(page: &Page, a: &Actions, rows: &[ChannelRow], template: &ImageField) -> View {
    let p = gp();
    let areas = area_choices(page, rows);
    let mut b = Fitted::new(vec![
        col("#", 28.0),
        col("In the files", 120.0),
        col("Light (in / out)", 120.0),
        col("Colour", 64.0),
        col("Marker", 120.0),
        col("Use", 118.0),
        col("Measure", 250.0),
    ]);
    let marker_w = look::columns::field(rows.iter().map(|r| r.marker.get_untracked()), 104.0);
    let off: Vec<bool> = rows
        .iter()
        .map(|r| r.use_as == ImageChannelUse::NotUsed)
        .collect();
    let (shown, folded) = shown_rows(&off, page.g.channels_all);
    for ix in shown {
        let r = &rows[ix];
        let channel = template.channels.get(ix);
        let colour = page.imaging.colour_with(r.colour.as_deref(), ix);
        let set_colour = a.channel_colour.clone();
        let mut colours: Vec<(String, bool, Act)> = COLOURS
            .iter()
            .map(|(name, hex)| {
                let set = set_colour.clone();
                let hex = hex.to_string();
                let on = r.colour.as_deref() == Some(hex.as_str());
                (
                    name.to_string(),
                    on,
                    Rc::new(move || set(ix, Some(hex.clone()))) as Act,
                )
            })
            .collect();
        colours.push((
            "From the Wavelength".into(),
            r.colour.is_none(),
            Rc::new({
                let set = set_colour.clone();
                move || set(ix, None)
            }) as Act,
        ));
        let uses: Vec<(String, bool, Act)> = words::USES
            .iter()
            .map(|u| {
                let set = a.channel_use.clone();
                let u = *u;
                (
                    words::use_label(u).to_string(),
                    u == r.use_as,
                    Rc::new(move || set(ix, u)) as Act,
                )
            })
            .collect();
        let off = r.use_as == ImageChannelUse::NotUsed;
        let colour_face = view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_4))
            .role(AccessibilityRole::Button)
            .label(format!("Colour of channel {}", ix + 1))
            .test_id(&format!("channels-colour-{ix}"))
            .on_press(move || {
                use nsh_core::element::desktop::{MenuItem, popup_menu};
                let menu = colours
                    .iter()
                    .map(|(label, on, act)| {
                        let act = act.clone();
                        MenuItem::new(label.clone())
                            .checked(*on)
                            .on_select(move || act())
                    })
                    .collect();
                drop(popup_menu(menu));
            })
            .child(swatch(data_colour(&colour).unwrap_or(p.muted)))
            .child(crate::icons::icon("chevron.down", look::icon_tick, p.muted));
        let row = table_row(false, ix % 2 == 1);
        let picked = COLOURS
            .iter()
            .find(|(_, hex)| r.colour.as_deref() == Some(*hex))
            .map_or("From the Wavelength", |(name, _)| *name);
        let marker = field(r.marker, "Name")
            .w(px(marker_w))
            .test_id(&format!("channels-marker-{ix}"));
        b.row(
            if off { row.opacity(0.6) } else { row },
            vec![
                said((ix + 1).to_string()),
                said(channel.map_or_else(
                    || format!("Channel {}", ix + 1),
                    |c| words::channel_name(c, ix),
                )),
                said(channel.map_or_else(|| "unknown".into(), words::light)),
                Held::new(colour_face, SWATCH + look::GAP_4 + look::icon_tick())
                    .and(copied(picked)),
                Held::new(marker, marker_w).and(typed(r.marker)),
                dropped(
                    words::use_label(r.use_as),
                    104.0,
                    &format!("channels-use-{ix}"),
                    uses,
                ),
                measure_cell(page, a, ix, r, rows, &areas),
            ],
        );
    }
    let fold = a.channels_all.clone();
    if folded > 0 {
        b.whole(
            table_row(false, false).opacity(0.6).child(cell(
                None,
                row()
                    .gap(px(look::GAP_8))
                    .child(t(format!("and {folded} more, not used")))
                    .child(
                        small_button("Show Them", Kind::Plain, true, move || fold(true))
                            .select_none()
                            .test_id("channels-show-unused"),
                    ),
            )),
        );
    } else if page.g.channels_all && rows.len() > FOLD {
        b.whole(
            table_row(false, false).child(cell(
                None,
                small_button("Fold the Not Used", Kind::Plain, true, move || fold(false))
                    .select_none()
                    .test_id("channels-fold-unused"),
            )),
        );
    }
    b.draw(table_box().test_id("channels-table"), 0.0)
}

/// Each in-use channel's settings across the sample fields, then the
/// fields' own.
fn settings_table(page: &Page, rows: &[ChannelRow]) -> View {
    let p = gp();
    let fields: Vec<&ImageField> = usable(page.imaging)
        .filter(|f| f.role == ImageRole::Sample && !f.display_only)
        .collect();
    let shown: Vec<(usize, &ChannelRow)> = rows
        .iter()
        .enumerate()
        .filter(|(_, r)| r.use_as != ImageChannelUse::NotUsed)
        .collect();
    let mut columns = vec![col("From the files", 120.0)];
    for (ix, r) in &shown {
        let colour = page.imaging.colour_with(r.colour.as_deref(), *ix);
        let name = r.marker.get();
        let name = if name.trim().is_empty() {
            format!("Channel {}", ix + 1)
        } else {
            name
        };
        let swatch = swatch(data_colour(&colour).unwrap_or(p.muted));
        columns.push(headed(
            Held::line(vec![Held::new(swatch, SWATCH), strong(name)]),
            130.0,
        ));
    }
    if shown.is_empty() {
        columns.push(headed(Held::nothing(), 130.0));
    }
    let mut b = Fitted::new(columns);
    let mut odd = false;
    for (key, label) in words::CHANNEL_SETTINGS {
        let mut cells = vec![fitted::muted(label)];
        odd = !odd;
        for (ix, _) in &shown {
            let values: Vec<&str> = fields
                .iter()
                .filter_map(|f| f.channels.get(*ix))
                .filter_map(|c| c.settings.get(key).map(String::as_str))
                .collect();
            cells.push(setting_text(&words::setting(&values)));
        }
        if shown.is_empty() {
            cells.push(Held::nothing());
        }
        b.row(table_row(false, odd), cells);
    }
    for (label, value) in words::field_settings(page.imaging) {
        b.across(
            table_row(false, odd),
            fitted::muted(label),
            setting_text(&value),
        );
        odd = !odd;
    }
    b.draw(table_box().test_id("channels-settings"), 0.0)
}

fn setting_text(value: &words::Setting) -> Held {
    let p = gp();
    match value {
        words::Setting::One(v) => said(v.clone()),
        words::Setting::Differs(v) => tinted(v.clone(), p.warn),
        words::Setting::Unknown => {
            let width = look::columns::words().italic().width("unknown");
            Held::new(cell_text("unknown").text_color(p.muted).italic(), width)
        }
    }
}

pub fn channels_footer(page: &Page, a: &Actions) -> View {
    let busy = page.sending() || page.g.running.is_some();
    let done = matches!(
        page.status(GuidedStepId::Channels),
        GuidedStatus::Done | GuidedStatus::Warning
    );
    let unnamed = page.g.channels.as_ref().is_some_and(|rows| {
        rows.iter()
            .any(|r| r.use_as != ImageChannelUse::NotUsed && r.marker.get().trim().is_empty())
    });
    let (kind, message) = if !page.confirmed() {
        (Mark::Warn, "Confirm Your images first.".to_string())
    } else if unnamed {
        (
            Mark::Warn,
            "Name every channel in use to continue.".to_string(),
        )
    } else {
        (Mark::Ok, "Ready to continue".to_string())
    };
    let (save, open) = (a.save_channels.clone(), a.open.clone());
    let changed = changed(page);
    // Measure's choices differ from the record (or are still guesses):
    // Continue saves them before going on.
    let measure_unsaved = page.g.channels.as_ref().is_some_and(|rows| {
        let now = super::super::cells_run::markers_chosen(
            rows,
            page.g.cells.measure.as_deref().unwrap_or(&[]),
        );
        facts::channels(page.analysis).positive_cells.as_ref() != Some(&now)
    });
    let send = a
        .cells
        .act(|wb| wb.images_send_markers(Some(GuidedStepId::Samples)));
    let open = Rc::new(move |id: GuidedStepId| {
        if measure_unsaved {
            send();
        } else {
            open(id);
        }
    });
    bar(
        kind,
        message,
        vec![
            small_button(
                "Continue",
                Kind::Primary,
                page.confirmed() && !unnamed && !busy,
                move || {
                    if done && !changed {
                        open(GuidedStepId::Samples);
                    } else {
                        save();
                    }
                },
            )
            .test_id("guided-continue"),
        ],
    )
}

/// The line under Measure's note: a vessel marker's guess and its
/// coverage marker (question 533), or the cells' guess.
fn guess_note(page: &Page, rows: &[ChannelRow]) -> String {
    let areas = area_choices(page, rows);
    let name = |i: usize| {
        rows.get(i)
            .map(|r| r.marker.get().trim().to_string())
            .unwrap_or_default()
    };
    let vessel = areas
        .iter()
        .enumerate()
        .find(|(_, (c, guess))| *guess && c.vessels)
        .map(|(i, (c, _))| (name(i), c.coverage.map(|j| name(j as usize))));
    words::measure_guess_note(
        vessel
            .as_ref()
            .map(|(m, cover)| (m.as_str(), cover.as_deref())),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(used: usize, unused: usize) -> Vec<bool> {
        (0..used + unused).map(|i| i >= used).collect()
    }

    #[test]
    fn many_unused_channels_fold_under_one_row() {
        // The thymus file: 3 used of 44, five not used shown, 36 folded.
        let (shown, folded) = shown_rows(&rows(3, 41), false);
        assert_eq!(shown, (0..8).collect::<Vec<_>>());
        assert_eq!(folded, 36);
        let (shown, folded) = shown_rows(&rows(3, 41), true);
        assert_eq!((shown.len(), folded), (44, 0));
        // A few channels never fold.
        let (shown, folded) = shown_rows(&rows(2, 8), false);
        assert_eq!((shown.len(), folded), (10, 0));
    }
}
