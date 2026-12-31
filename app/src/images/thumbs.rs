//! The strip under the picture in an analysis (`v-tab`, `v-flagged`): the
//! filter, Next Flagged, the keys' hint, and the fields as 44-point
//! thumbnails grouped by sample, the shown one ringed in the accent,
//! flagged ones marked, left-out ones faint with a dashed edge. Only the
//! thumbnails in view load, each at its coarsest level.

use nsh_core::element::desktop::{MenuItem, popup_menu};
use nsh_core::prelude::*;
use sandhill_proto::{ImageLayer, ImageSource};

use super::geometry;
use super::paint::{self, black};
use super::strip::{Filter, Strip};
use super::tiles::{Priority, TileKey};
use super::{Doc, Opened};
use crate::icons::icon;
use crate::look::{self, palette};
use crate::workbench::Workbench;

/// The strip's height (`strip`).
pub const STRIP_H: f32 = 92.0;
/// A thumbnail's side.
pub const THUMB: f32 = 44.0;
/// Between thumbnails, and between samples.
const THUMB_GAP: f32 = 2.0;
const GROUP_GAP: f32 = 10.0;
/// Thumbnails this far outside the strip's view load too.
const AHEAD: f32 = 100.0;

/// Where each shown field's thumbnail starts along the strip, in points:
/// the samples' groups side by side, each as wide as its thumbnails.
pub fn positions(groups: &[(String, Vec<usize>)]) -> Vec<(usize, f32)> {
    let mut out = Vec::new();
    let mut x = 0.0;
    for (_, fields) in groups {
        for (k, &i) in fields.iter().enumerate() {
            out.push((i, x + k as f32 * (THUMB + THUMB_GAP)));
        }
        x += fields.len() as f32 * (THUMB + THUMB_GAP) - THUMB_GAP + GROUP_GAP;
    }
    out
}

/// A field's source in the analysis.
fn source(project: &str, id: &str) -> ImageSource {
    ImageSource::Analysis {
        project: project.to_string(),
        field: id.to_string(),
    }
}

pub fn strip_view(wb: &Workbench, doc: &Doc) -> View {
    let p = palette();
    // What part of the strip is in view.
    let shown = signal((0.0_f32, 800.0_f32));
    let scroller = element_ref();
    let (filter_doc, flag_doc, flag_wb) = (doc.clone(), doc.clone(), wb.clone());
    let filter_wb = wb.clone();
    // The thumbnails in view, wanted.
    let (want_doc, want_wb) = (doc.clone(), wb.clone());
    effect(move || {
        let Some(strip) = want_doc.strip.get() else {
            return;
        };
        let Some(project) = want_doc.project.get() else {
            return;
        };
        let (from, width) = shown.get();
        let groups = strip.shown(&want_doc.filter.get());
        let images = &want_wb.images;
        let mut keys = Vec::new();
        for (i, x) in positions(&groups) {
            if x + THUMB < from - AHEAD || x > from + width + AHEAD {
                continue;
            }
            let src = source(&project, &strip.fields[i].id);
            images.ensure_open(&want_wb, &src);
            if let Some(opened) = images.opened_for(&src) {
                keys.extend(coarse_keys(&opened, &thumb_on(&want_doc, &opened)));
            }
        }
        let handle = images.tiles.want(&want_wb, Priority::Thumb, keys);
        cleanup(move || drop(handle));
    });
    // The shown field's thumbnail scrolled into view.
    let follow_doc = doc.clone();
    effect(move || {
        let Some(id) = follow_doc.source.get().and_then(|s| match s {
            ImageSource::Analysis { field, .. } => Some(field),
            ImageSource::File { .. } => None,
        }) else {
            return;
        };
        let Some(strip) = follow_doc.strip.get() else {
            return;
        };
        let groups = strip.shown(&follow_doc.filter.get());
        let Some(x) = positions(&groups)
            .into_iter()
            .find(|(i, _)| strip.fields[*i].id == id)
            .map(|(_, x)| x)
        else {
            return;
        };
        let (from, width) = untracked(|| shown.get());
        if x < from || x + THUMB > from + width {
            let to = (x - width / 2.0 + THUMB / 2.0).max(0.0);
            request_animation_frame(move |_| {
                scroller.scroll_to(point(px(to), px(0.0)), true);
            });
        }
    });
    let bar = view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_6))
        .child(dynamic(move || {
            let hidden = hidden_names(&filter_wb, &filter_doc);
            let label = match (filter_doc.filter.get(), &hidden) {
                (Filter::Sample(s), Some(names)) => super::hidden_name(names, &s),
                (Filter::Group(_), Some(_)) => "One group".into(),
                (filter, _) => filter.label(),
            };
            let doc = filter_doc.clone();
            crate::viewers::bar_button(None, &label)
                .child(icon("chevron.down", look::icon_small, p.muted))
                .test_id("image-filter")
                .on_press(move || filter_menu(&doc, hidden.is_some()))
        }))
        .child(
            crate::window::button("Next Flagged", false)
                .test_id("image-next-flagged")
                .on_press(move || super::next_flagged(&flag_wb, &flag_doc)),
        )
        .child(view().flex_1())
        .child(hint());
    let rows_doc = doc.clone();
    let rows_wb = wb.clone();
    let thumbs = dynamic(move || {
        let strip = rows_doc.strip.get()?;
        let filter = rows_doc.filter.get();
        let hidden = hidden_names(&rows_wb, &rows_doc);
        let groups = strip.shown(&filter);
        if groups.is_empty() {
            return Some(
                view().h(px(THUMB + 16.0)).justify_center().child(
                    text(match filter {
                        Filter::Flagged => "No field is flagged.",
                        Filter::LeftOut => "No field is left out.",
                        _ => "No fields.",
                    })
                    .text_size(move || px(look::small()))
                    .text_color(p.muted),
                ),
            );
        }
        let mut row = view().flex_row().items_start().gap(px(GROUP_GAP));
        for (sample, fields) in groups {
            let mut cells = view().flex_row().gap(px(THUMB_GAP));
            for i in fields.iter().copied() {
                cells = cells.child(thumbnail(&rows_wb, &rows_doc, &strip, i));
            }
            let width = fields.len() as f32 * (THUMB + THUMB_GAP) - THUMB_GAP;
            row = row.child(
                view()
                    .w(px(width))
                    .gap(px(look::GAP_2))
                    .child(
                        text(match &hidden {
                            Some(names) => super::hidden_name(names, &sample),
                            None => sample,
                        })
                        .text_size(move || px(look::caption()))
                        .text_color(p.muted)
                        .number_of_lines(1)
                        .text_overflow(nsh_core::EllipsizeMode::Tail),
                    )
                    .child(cells),
            );
        }
        Some(row)
    });
    // 92 points: 4 above, the bar's 26-point Button row, then each
    // sample's name and its 44-point thumbnails.
    view()
        .h(px(STRIP_H))
        .flex_none()
        .px(px(look::GAP_12))
        .pt(px(look::GAP_4))
        .bg(look::liquid::content)
        .border_t(px(look::HAIRLINE))
        .border_color(p.line)
        .test_id("image-strip")
        .child(bar)
        .child(
            scroll()
                .horizontal()
                .element_ref(&scroller)
                .on_scroll(move |e: &ScrollEvent| {
                    shown.set((e.offset.x.0, e.size.width.0));
                })
                .on_layout(move |b: &Bounds<Points>| {
                    let (from, width) = shown.get_untracked();
                    if (width - b.size.width.0).abs() > 0.5 {
                        shown.set((from, b.size.width.0));
                    }
                })
                .child(thumbs),
        )
}

/// The samples' stand-in names while a positive line is set with the group
/// names hidden (tracked).
fn hidden_names(wb: &Workbench, doc: &Doc) -> Option<std::collections::BTreeMap<String, String>> {
    let project = doc.project.get()?;
    wb.images_hidden_names(&project)
}

/// The coarsest tile of each channel switched on (`on`) of `opened`'s
/// finding layer: a Not used channel costs no reader.
fn coarse_keys(opened: &Opened, on: &[bool]) -> Vec<TileKey> {
    let f = &opened.field;
    let mut keys = Vec::new();
    for at in geometry::all_tiles(f.width, f.height, opened.tile, opened.coarse()) {
        for c in 0..f.channels.len() {
            if on.get(c).copied().unwrap_or(true) {
                keys.push(TileKey::new(opened, ImageLayer::Finding, c as u32, at));
            }
        }
    }
    keys
}

/// The channels a thumbnail draws: the tab's switched on, or for a
/// field with other channels its own start (Not used ones off).
fn thumb_on(doc: &Doc, opened: &Opened) -> Vec<bool> {
    let on = doc.on.get();
    if on.len() == opened.field.channels.len() {
        on
    } else {
        doc.record.with(|r| opened.starts_on(r.as_deref()))
    }
}

/// One field's thumbnail: its projection at its coarsest level, with the
/// shown ranges while they are the same for every field, else its own.
fn thumbnail(wb: &Workbench, doc: &Doc, strip: &Strip, i: usize) -> View {
    let p = palette();
    let field = strip.fields[i].clone();
    let images = wb.images.clone();
    let (pic_doc, ring_doc, press_doc, press_wb) =
        (doc.clone(), doc.clone(), doc.clone(), wb.clone());
    let id = field.id.clone();
    let current = computed(move || {
        ring_doc
            .source
            .with(|s| matches!(s, Some(ImageSource::Analysis { field, .. }) if *field == id))
    });
    let pic_id = field.id.clone();
    let picture = dynamic(move || {
        let project = pic_doc.project.get()?;
        let opened = images.opened_for(&source(&project, &pic_id))?;
        let n = opened.field.channels.len();
        let on = thumb_on(&pic_doc, &opened);
        let ranges = pic_doc.ranges.get();
        let ranges = if pic_doc.same.get() && ranges.len() == n {
            ranges
        } else {
            (0..n)
                .map(|c| opened.field.ranges.get(c).copied().unwrap_or_default())
                .collect()
        };
        let f = &opened.field;
        let zoom = f64::from(THUMB) / f64::from(f.width.max(f.height).max(1));
        let left = (f64::from(THUMB) - f64::from(f.width) * zoom) / 2.0;
        let top = (f64::from(THUMB) - f64::from(f.height) * zoom) / 2.0;
        Some(paint::tiles_view(
            &images,
            &opened,
            ImageLayer::Finding,
            &on,
            &ranges,
            (left, top, zoom),
            (f64::from(THUMB), f64::from(THUMB)),
            opened.coarse(),
            true,
            None,
        ))
    });
    let go = field.id.clone();
    let mut cell = view()
        .relative()
        .size(px(THUMB))
        .flex_none()
        .rounded(px(3.0))
        .overflow_hidden()
        .bg(black())
        .test_id(&format!("image-thumb-{}", field.id))
        .tooltip(look::tip(&hidden_names(wb, doc).map_or_else(
            || {
                field.named.clone().unwrap_or_else(|| {
                    format!(
                        "{} · {}",
                        field.sample,
                        super::words::file_name(&field.file)
                    )
                })
            },
            |names| super::hidden_name(&names, &field.sample),
        )))
        .on_press(move || super::go_field(&press_wb, &press_doc, &go))
        .child(picture)
        .child(when(
            move || current.get(),
            move || {
                view()
                    .absolute()
                    .top(px(0.0))
                    .left(px(0.0))
                    .size_full()
                    .rounded(px(3.0))
                    .border(px(2.0))
                    .border_color(crate::look::accent_mark)
            },
        ));
    if field.flagged {
        cell = cell.child(view().absolute().top(px(2.0)).right(px(2.0)).child(icon(
            "warning",
            look::icon_tick,
            p.warn,
        )));
    }
    if field.left_out {
        cell = cell.opacity(0.4).child(
            view()
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .size_full()
                .rounded(px(3.0))
                .border(px(1.0))
                .border_dashed()
                .border_color(p.muted),
        );
    }
    cell
}

/// The filter's menu: All fields, Flagged fields, Left out, each sample,
/// each group.
fn filter_menu(doc: &Doc, hidden: bool) {
    let Some(strip) = doc.strip.get_untracked() else {
        return;
    };
    let now = doc.filter.get_untracked();
    let mut items = Vec::new();
    for choice in strip.filters() {
        match choice {
            None => items.push(MenuItem::separator()),
            // No sample or group to pick while their names are hidden.
            Some(Filter::Sample(_) | Filter::Group(_)) if hidden => {}
            Some(filter) => {
                let doc = doc.clone();
                let picked = filter == now;
                items.push(
                    MenuItem::new(filter.label())
                        .checked(picked)
                        .on_select(move || doc.filter.set(filter.clone())),
                );
            }
        }
    }
    drop(popup_menu(items));
}

/// "← → field ↑ ↓ sample", the keys drawn as caps.
fn hint() -> View {
    let p = palette();
    let cap = |k: &str| {
        view()
            .px(px(3.0))
            .rounded(px(3.0))
            .border(px(look::HAIRLINE))
            .border_color(p.line)
            .child(
                text(k.to_string())
                    .text_size(move || px(look::caption()))
                    .text_color(p.muted),
            )
    };
    let word = |w: &str| {
        text(w.to_string())
            .text_size(move || px(look::small()))
            .text_color(p.muted)
    };
    view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_2))
        .child(cap("←"))
        .child(cap("→"))
        .child(word("field").ml(px(look::GAP_2)).mr(px(look::GAP_6)))
        .child(cap("↑"))
        .child(cap("↓"))
        .child(word("sample").ml(px(look::GAP_2)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thumbnails_sit_side_by_side_by_sample() {
        let groups = vec![
            ("P01_N".to_string(), vec![0, 1, 2]),
            ("P01_T".to_string(), vec![3]),
            ("P02_N".to_string(), vec![4, 5]),
        ];
        let at = positions(&groups);
        assert_eq!(at[0], (0, 0.0));
        assert_eq!(at[2], (2, 92.0));
        // Three thumbnails (136 points) and the gap between samples.
        assert_eq!(at[3], (3, 146.0));
        assert_eq!(at[4], (4, 200.0));
    }
}
