//! An image tab's bar (`imageView`'s `ivbar`): ← and → for the previous
//! and next field (from Files, file), the place ("P01_T · field 3 of 6"
//! bold, "· P01_T_field03.czi" muted), a series picker for a file with
//! several, then −, Fit, the zoom, Actual Size, + and the hand, as the
//! preview's bar. While the picture can't show, the file's name and kind.
//!
//! The editor's bar names no file elsewhere (2026-11-29); the image view's
//! drawings, approved on 2026-12-01, put the place here, and are followed.

use nsh_core::element::desktop::{MenuItem, popup_menu};
use nsh_core::prelude::*;
use sandhill_proto::ImageSource;

use super::{Doc, State, files, view, words};
use crate::icons::icon;
use crate::look::{self, palette};
use crate::viewers::bar_button;
use crate::workbench::Workbench;

/// The bar's place words for the document (tracked).
pub fn place(wb: &Workbench, doc: &Doc) -> (String, String) {
    let rel = doc.rel.get();
    let ready = matches!(doc.state.get(), State::Ready | State::Opening)
        && doc.opened.with(Option::is_some);
    if !ready {
        return (
            words::file_name(&rel).to_string(),
            format!("· {}", words::file_kind(&rel)),
        );
    }
    if doc.in_analysis() {
        let opened = doc.opened.get();
        let id = match doc.source.get() {
            Some(ImageSource::Analysis { field, .. }) => field,
            _ => String::new(),
        };
        let strip = doc.strip.get();
        let (index, count) = strip
            .as_ref()
            .and_then(|s| s.in_sample(&id))
            .unwrap_or((0, 1));
        // The strip's, so the bar names a field moved to before its
        // picture comes.
        let sample = strip
            .as_ref()
            .and_then(|s| s.field(&id).map(|f| f.sample.clone()))
            .or_else(|| opened.as_ref().map(|o| o.field.sample.clone()))
            .unwrap_or_default();
        let flagged = strip
            .as_ref()
            .and_then(|s| s.field(&id))
            .filter(|f| f.flagged)
            .and_then(|_| {
                let record = doc.record.get()?;
                let opened = opened.as_ref()?;
                words::flag_words(record.quality.as_ref(), &id, |c| {
                    opened
                        .field
                        .planes
                        .iter()
                        .position(|p| p.channel == c)
                        .and_then(|k| opened.field.channels.get(k))
                        .and_then(|ch| ch.name.clone())
                })
            });
        // While a positive line is set with the group names hidden, the
        // sample's stand-in name, and neither the file's nor the folder's.
        let hidden = doc
            .project
            .get()
            .and_then(|p| wb.images_hidden_names(&p))
            .map(|names| super::hidden_name(&names, &sample));
        if let Some(name) = hidden {
            let (bold, _) = words::analysis_place(&name, index, count, &rel, None);
            return (bold, "· names hidden while the line is set".into());
        }
        let (bold, muted) = words::analysis_place(&sample, index, count, &rel, flagged.as_deref());
        // A name repeated between folders (BBBC006's focus levels) says
        // which folder this one is in.
        let named = strip
            .as_ref()
            .and_then(|s| s.field(&id))
            .and_then(|f| f.named.clone());
        return (named.unwrap_or(bold), muted);
    }
    let (index, count) = files::folder_files(wb, &rel)
        .map(|(at, list)| (at, list.len()))
        .unwrap_or((0, 1));
    words::files_place(&rel, index, count, &files::folder_name(wb, &rel))
}

/// The bar, for the shown image tab.
pub fn bar(wb: &Workbench) -> View {
    let images = wb.images.clone();
    let wb = wb.clone();
    view()
        .flex_1()
        .min_w(px(0.0))
        .flex_row()
        .items_center()
        .child(dynamic(move || {
            let doc = images.doc.get()?;
            Some(contents(&wb, &doc))
        }))
}

fn contents(wb: &Workbench, doc: &Doc) -> View {
    let p = palette();
    let (place_wb, place_doc) = (wb.clone(), doc.clone());
    let place = dynamic(move || {
        let (bold, muted) = place(&place_wb, &place_doc);
        view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_4))
            .flex_shrink(1.0)
            .min_w(px(0.0))
            .test_id("image-place")
            .child(
                text(bold)
                    .text_size(move || px(look::label()))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text)
                    .number_of_lines(1)
                    .flex_none(),
            )
            .child(
                text(muted)
                    .text_size(move || px(look::label()))
                    .text_color(p.muted)
                    .number_of_lines(1)
                    .text_overflow(nsh_core::EllipsizeMode::Tail)
                    .flex_shrink(1.0)
                    .min_w(px(0.0)),
            )
    });
    let ready_doc = doc.clone();
    let ready = computed(move || {
        ready_doc.opened.with(Option::is_some)
            && matches!(ready_doc.state.get(), State::Ready | State::Opening)
    });
    let (arrows_wb, arrows_doc) = (wb.clone(), doc.clone());
    let arrows = move || {
        let analysis = arrows_doc.in_analysis();
        let (wb_l, doc_l, wb_r, doc_r) = (
            arrows_wb.clone(),
            arrows_doc.clone(),
            arrows_wb.clone(),
            arrows_doc.clone(),
        );
        view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_2))
            .flex_none()
            .child(
                bar_button(Some("previous"), "")
                    .tooltip(look::tip(if analysis {
                        "Previous field (←)"
                    } else {
                        "Previous file (←)"
                    }))
                    .test_id("image-previous")
                    .on_press(move || super::step(&wb_l, &doc_l, -1, 0)),
            )
            .child(
                bar_button(Some("next"), "")
                    .tooltip(look::tip(if analysis {
                        "Next field (→)"
                    } else {
                        "Next file (→)"
                    }))
                    .test_id("image-next")
                    .on_press(move || super::step(&wb_r, &doc_r, 1, 0)),
            )
    };
    let (series_wb, series_doc) = (wb.clone(), doc.clone());
    let series = dynamic(move || {
        if series_doc.in_analysis() {
            return None;
        }
        let opened = series_doc.opened.get()?;
        if opened.series.len() < 2 {
            return None;
        }
        let now = opened.field.planes.first().map_or(0, |p| p.series);
        let at = opened
            .series
            .iter()
            .position(|f| f.planes.first().is_some_and(|p| p.series == now))
            .unwrap_or(0);
        let rel = series_doc.rel.get_untracked();
        let label = format!(
            "{} of {} {}",
            at + 1,
            opened.series.len(),
            words::series_word(&rel, opened.series.len())
        );
        let (wb, doc) = (series_wb.clone(), series_doc.clone());
        Some(
            bar_button(None, &label)
                .child(icon("chevron.down", look::icon_small, p.muted))
                .test_id("image-series")
                .tooltip(look::tip("Show another of the file's pictures (↑ ↓)"))
                .on_press(move || series_menu(&wb, &doc)),
        )
    });
    let (cells_wb, cells_doc) = (wb.clone(), doc.clone());
    let zoom_doc = doc.clone();
    let tools = move || {
        let (out_doc, fit_doc, pct_doc, one_doc, in_doc, hand_doc) = (
            zoom_doc.clone(),
            zoom_doc.clone(),
            zoom_doc.clone(),
            zoom_doc.clone(),
            zoom_doc.clone(),
            zoom_doc.clone(),
        );
        view()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .flex_none()
            .child(
                bar_button(None, "−")
                    .tooltip(look::tip("Zoom out"))
                    .test_id("image-zoom-out")
                    .on_press(move || {
                        view::zoom_step(&out_doc, 1.0 / crate::images::geometry::ZOOM_STEP)
                    }),
            )
            .child(
                bar_button(None, "Fit")
                    .tooltip(look::tip("Fit to pane"))
                    .test_id("image-fit")
                    .on_press(move || view::fit(&fit_doc)),
            )
            .child(dynamic(move || {
                let zoom = view::geo(&pct_doc)?.zoom;
                Some(
                    text(format!("{:.0}%", zoom * 100.0))
                        .text_size(move || px(look::small()))
                        .text_color(p.muted)
                        .test_id("image-zoom"),
                )
            }))
            .child(
                bar_button(None, "Actual Size")
                    .tooltip(look::tip("Actual size: one screen point a pixel"))
                    .test_id("image-actual-size")
                    .on_press(move || view::zoom_to(&one_doc, 1.0)),
            )
            .child(
                bar_button(None, "+")
                    .tooltip(look::tip("Zoom in"))
                    .test_id("image-zoom-in")
                    .on_press(move || view::zoom_step(&in_doc, crate::images::geometry::ZOOM_STEP)),
            )
            .child(dynamic(move || {
                let hand = hand_doc.hand.get();
                let doc = hand_doc.clone();
                look::icon_button("preview.hand", false, move || hand)
                    .tooltip(look::tip(if hand {
                        "Back to the pointer"
                    } else {
                        "Move the picture"
                    }))
                    .test_id("image-hand")
                    .on_press(move || doc.hand.update(|h| *h = !*h))
            }))
    };
    let (regions_wb, regions_doc) = (cells_wb.clone(), cells_doc.clone());
    view()
        .flex_1()
        .min_w(px(0.0))
        .flex_row()
        .items_center()
        .gap(px(look::GAP_6))
        .test_id("image-bar")
        .child(when(move || ready.get(), arrows))
        .child(place)
        .child(series)
        .child(view().flex_1())
        .child(dynamic(move || super::cells::tools(&cells_wb, &cells_doc)))
        .child(dynamic(move || {
            super::regions::tools(&regions_wb, &regions_doc)
        }))
        .child(when(move || ready.get(), tools))
}

/// The file's readable series, to show another.
fn series_menu(wb: &Workbench, doc: &Doc) {
    let Some(opened) = doc.opened.get_untracked() else {
        return;
    };
    let now = opened.field.planes.first().map_or(0, |p| p.series);
    let mut items = Vec::new();
    for (i, f) in opened.series.iter().enumerate() {
        let Some(series) = f.planes.first().map(|p| p.series) else {
            continue;
        };
        let name = if f.name.is_empty() {
            format!("{}", i + 1)
        } else {
            format!("{} · {}", i + 1, f.name)
        };
        let (wb, doc) = (wb.clone(), doc.clone());
        items.push(
            MenuItem::new(format!("{name} · {} × {}", f.width, f.height))
                .checked(series == now)
                .on_select(move || super::go_series(&wb, &doc, series)),
        );
    }
    drop(popup_menu(items));
}
