//! Large images (`l-notiled`, `l-zoom`; questions 544 and 545): display
//! copies only for the channels shown, each planned as it comes into use
//! (`plan_image_display_pyramid`). An untiled file asks first, with the
//! copy's size and time; a tiled file's missing coarse levels are made
//! without asking (`prepare_image_display_pyramid`). Zoomed in, a map in
//! the corner shows where the view is, with the tiles still being read.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use nsh_core::element::{ImageSrc, svg};
use nsh_core::prelude::*;
use sandhill_proto::Call;

use super::Doc;
use super::view as iv;
use crate::look::{self, palette};
use crate::quick::view::small_button;
use crate::welcome::widgets::Kind;
use crate::workbench::Workbench;

/// Where the question stands for the shown file.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum State {
    #[default]
    Quiet,
    /// An untiled file: a copy for these channels, of about this size and
    /// time, waits for a yes.
    Ask {
        channels: Vec<u32>,
        bytes: u64,
        seconds: f64,
    },
    NotNow,
    Making(usize),
    Made {
        bytes: u64,
        seconds: f64,
    },
    Failed(String),
}

/// A document's display copies.
#[derive(Clone)]
pub struct PyramidUi {
    pub state: Signal<State>,
    /// Where the pyramid is written, as the daemon's plan says (`space`);
    /// else the device's own free space is shown.
    pub space: Signal<Option<Space>>,
    /// The source and channels already planned.
    planned: Rc<RefCell<BTreeSet<(String, u32)>>>,
    source: Rc<RefCell<String>>,
}

impl Default for PyramidUi {
    fn default() -> Self {
        Self::new()
    }
}

impl PyramidUi {
    pub fn new() -> Self {
        PyramidUi {
            state: signal(State::Quiet),
            space: signal(None),
            planned: Rc::default(),
            source: Rc::default(),
        }
    }
}

/// The channels shown and not yet planned are planned; called as the
/// picture or its channels change.
pub fn check(wb: &Workbench, doc: &Doc) {
    let (Some(opened), Some(daemon)) = (doc.opened.get_untracked(), wb.daemon()) else {
        return;
    };
    let ui = doc.pyramid.clone();
    let key = opened.key.to_string();
    if *ui.source.borrow() != key {
        *ui.source.borrow_mut() = key.clone();
        ui.planned.borrow_mut().clear();
        ui.state.set(State::Quiet);
    }
    if ui.state.get_untracked() == State::NotNow {
        return;
    }
    let on = doc.on.get_untracked();
    let shown = |i: usize| on.get(i).copied().unwrap_or(true);
    // Channels turned off (marked Not used in Channels, or by hand) leave
    // a question not yet answered, and are planned again when turned on.
    let off: Vec<u32> = opened
        .field
        .planes
        .iter()
        .enumerate()
        .filter(|(i, _)| !shown(*i))
        .map(|(_, p)| p.channel)
        .collect();
    for c in &off {
        ui.planned.borrow_mut().remove(&(key.clone(), *c));
    }
    ui.state.update(|s| {
        if let State::Ask { channels, .. } = s
            && channels.iter().any(|c| off.contains(c))
        {
            *s = drop_channels(s.clone(), &off);
        }
    });
    let channels: Vec<u32> = opened
        .field
        .planes
        .iter()
        .enumerate()
        .filter(|(i, _)| shown(*i))
        .map(|(_, p)| p.channel)
        .filter(|c| ui.planned.borrow_mut().insert((key.clone(), *c)))
        .collect();
    if channels.is_empty() {
        return;
    }
    let source = opened.source.clone();
    let wb2 = wb.clone();
    let doc = doc.clone();
    wb.task(async move {
        let mut quiet = Vec::new();
        // Each channel joins the question as its answer comes: the card
        // shows after the first, not after every channel was planned.
        for c in channels {
            let Ok(plan) = daemon
                .call::<serde_json::Value>(Call::PlanImageDisplayPyramid {
                    source: source.clone(),
                    channel: c,
                })
                .await
            else {
                continue;
            };
            if let Some(space) = Space::read(&plan["space"]) {
                doc.pyramid.space.set(Some(space));
            }
            if plan["requires_approval"].as_bool() == Some(true) {
                ask(
                    &doc,
                    &key,
                    c,
                    plan["estimate"]["bytes"].as_u64().unwrap_or(0),
                    plan["estimate"]["seconds"].as_f64().unwrap_or(0.0),
                );
            } else if plan["needs_copy"].as_bool() == Some(true) {
                quiet.push(c);
            }
        }
        // A tiled file's missing coarse levels: made without asking.
        for c in quiet {
            let _ = daemon
                .call::<serde_json::Value>(Call::PrepareImageDisplayPyramid {
                    source: source.clone(),
                    channel: c,
                    approved: false,
                })
                .await;
            wb2.images
                .tiles
                .forget_failures(&doc.pyramid.source.borrow());
        }
    });
}

/// The question without `off`'s channels, its size and time cut by the
/// same share (one file's channels each cost the same); none left, no
/// question.
fn drop_channels(state: State, off: &[u32]) -> State {
    let State::Ask {
        channels,
        bytes,
        seconds,
    } = state
    else {
        return state;
    };
    let before = channels.len().max(1);
    let kept: Vec<u32> = channels.into_iter().filter(|c| !off.contains(c)).collect();
    if kept.is_empty() {
        return State::Quiet;
    }
    let share = kept.len() as f64 / before as f64;
    State::Ask {
        bytes: (bytes as f64 * share).round() as u64,
        seconds: seconds * share,
        channels: kept,
    }
}

/// One more channel waits for the question: added to it, or the question
/// asked for it. While a pyramid is being made it is planned again
/// afterwards, and asked about then.
fn ask(doc: &Doc, key: &str, channel: u32, bytes: u64, seconds: f64) {
    doc.pyramid.state.update(|s| match s {
        State::Ask {
            channels,
            bytes: b,
            seconds: t,
        } => {
            channels.push(channel);
            *b += bytes;
            *t += seconds;
        }
        State::Making(_) => {
            doc.pyramid
                .planned
                .borrow_mut()
                .remove(&(key.to_string(), channel));
        }
        State::NotNow => {}
        other => {
            *other = State::Ask {
                channels: vec![channel],
                bytes,
                seconds,
            }
        }
    });
}

/// The room where a pyramid is written: free, Sandhill's reserve (the
/// smaller of 20 GB and a tenth of the disk), what the copy needs, and
/// whether it fits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Space {
    pub free_bytes: u64,
    pub reserve_bytes: u64,
    pub required_bytes: u64,
    pub can_prepare: bool,
}

impl Space {
    fn read(v: &serde_json::Value) -> Option<Space> {
        Some(Space {
            free_bytes: v["free_bytes"].as_u64()?,
            reserve_bytes: v["reserve_bytes"].as_u64().unwrap_or_default(),
            required_bytes: v["required_bytes"].as_u64().unwrap_or_default(),
            can_prepare: v["can_prepare"].as_bool().unwrap_or(true),
        })
    }
}

/// Make the Pyramid: each channel's copy made once, beside the analysis.
pub fn make(wb: &Workbench, doc: &Doc) {
    let (Some(opened), Some(daemon)) = (doc.opened.get_untracked(), wb.daemon()) else {
        return;
    };
    let State::Ask { channels, .. } = doc.pyramid.state.get_untracked() else {
        return;
    };
    doc.pyramid.state.set(State::Making(channels.len()));
    let source = opened.source.clone();
    let key = opened.key.to_string();
    let (wb2, doc) = (wb.clone(), doc.clone());
    wb.task(async move {
        let (mut bytes, mut seconds) = (0_u64, 0.0_f64);
        for c in channels {
            match daemon
                .call::<serde_json::Value>(Call::PrepareImageDisplayPyramid {
                    source: source.clone(),
                    channel: c,
                    approved: true,
                })
                .await
            {
                Ok(done) => {
                    bytes += done["actual"]["bytes"].as_u64().unwrap_or(0);
                    seconds += done["actual"]["seconds"].as_f64().unwrap_or(0.0);
                }
                Err(err) => {
                    doc.pyramid.state.set(State::Failed(format!("{err:#}")));
                    return;
                }
            }
        }
        wb2.images.tiles.forget_failures(&key);
        doc.pyramid.state.set(State::Made { bytes, seconds });
        // Channels that came in while it was being made.
        check(&wb2, &doc);
    });
}

/// A time taken: "41 seconds", "6 minutes", "1.2 hours".
fn took(seconds: f64) -> String {
    let s = seconds.round().max(1.0);
    if s < 90.0 {
        format!("{s:.0} {}", if s == 1.0 { "second" } else { "seconds" })
    } else if s < 5400.0 {
        format!("{:.0} minutes", s / 60.0)
    } else {
        format!("{:.1} hours", s / 3600.0)
    }
}

/// "about 1.1 GB".
pub fn size(bytes: u64) -> String {
    let b = bytes as f64;
    if b >= 1e9 {
        format!("about {:.1} GB", b / 1e9)
    } else {
        format!("about {:.0} MB", (b / 1e6).max(1.0))
    }
}

/// "812 GB".
pub fn free_line(bytes: u64) -> String {
    let b = bytes as f64;
    if b >= 1e9 {
        format!("{:.0} GB", b / 1e9)
    } else {
        format!("{:.0} MB", b / 1e6)
    }
}

/// "about 6 minutes".
pub fn time(seconds: f64) -> String {
    if seconds < 90.0 {
        "about a minute".into()
    } else if seconds < 5400.0 {
        format!("about {:.0} minutes", seconds / 60.0)
    } else {
        format!("about {:.1} hours", seconds / 3600.0)
    }
}

/// The question over the picture, while it waits or the copy is made
/// (tracked).
pub fn card(wb: &Workbench, doc: &Doc) -> Option<View> {
    let state = doc.pyramid.state.get();
    let opened = doc.opened.get()?;
    let name = opened
        .field
        .planes
        .first()
        .map(|p| p.file.rsplit('/').next().unwrap_or(&p.file).to_string())
        .unwrap_or_else(|| opened.field.name.clone());
    let p = palette();
    let small = |s: String, muted: bool| {
        text(s)
            .text_size(move || px(look::small()))
            .text_color(if muted { p.muted } else { p.text })
    };
    let body = match state {
        State::Ask {
            channels,
            bytes,
            seconds,
        } => {
            let n = channels.len();
            let (not_doc, make_wb, make_doc) = (doc.clone(), wb.clone(), doc.clone());
            let where_ = if wb.host == sandhill_link::LOCAL {
                "This Mac".to_string()
            } else {
                wb.host.clone()
            };
            let space = doc.pyramid.space.get();
            let fits = space.is_none_or(|s| s.can_prepare);
            let free = space.map(|s| s.free_bytes).or_else(|| {
                wb.guide.images.with(|g| {
                    g.stats
                        .as_ref()
                        .and_then(|s| s.disk.as_ref())
                        .map(|d| d.available)
                })
            });
            view()
                .gap(px(look::GAP_6))
                .child(
                    text(format!(
                        "{name} isn’t tiled: it is stored in strips, one row of pixels after another. Panning would read most of the file for every move."
                    ))
                    .text_size(move || px(look::small()))
                    .text_color(p.warn),
                )
                .child(
                    view()
                        .flex_row()
                        .gap(px(look::GAP_12))
                        .child(small(
                            format!(
                                "A pyramid for the {} in use",
                                if n == 1 { "channel".to_string() } else { format!("{n} channels") }
                            ),
                            false,
                        ))
                        .child(small(size(bytes), true)),
                )
                .child(
                    view()
                        .flex_row()
                        .gap(px(look::GAP_12))
                        .child(small(format!("Time on {where_}"), false))
                        .child(small(time(seconds), true)),
                )
                .children(free.map(|bytes| {
                    view()
                        .flex_row()
                        .gap(px(look::GAP_12))
                        .child(small(format!("Free on {where_}"), false))
                        .child(small(
                            format!("{}; Sandhill’s free-space reserve applies", free_line(bytes)),
                            true,
                        ))
                }))
                .children(space.filter(|s| !s.can_prepare).map(|s| {
                    text(format!(
                        "Not enough room: the pyramid needs {}, and Sandhill keeps {} free.",
                        free_line(s.required_bytes),
                        free_line(s.reserve_bytes)
                    ))
                    .text_size(move || px(look::small()))
                    .text_color(p.warn)
                    .test_id("image-pyramid-no-room")
                }))
                .child(small(
                    "Made once, beside the analysis in Sandhill’s own folder, and used for showing only: measuring reads the original. Another channel gets its copy when you turn it on. Sizes and times are estimates until made.".into(),
                    true,
                ))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(look::GAP_6))
                        .px(px(look::GAP_8))
                        .py(px(look::GAP_6))
                        .rounded(px(look::CONTROL_RADIUS))
                        .bg(p.ink(look::ROW_HOVER))
                        .child(
                            view()
                                .flex_1()
                                .child(
                                    text("Make a pyramid for showing?")
                                        .text_size(move || px(look::small()))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(p.text),
                                )
                                .child(small(
                                    "Without it, the file opens at its smallest size only.".into(),
                                    true,
                                )),
                        )
                        .child(
                            small_button("Not Now", Kind::Plain, true, move || {
                                not_doc.pyramid.state.set(State::NotNow)
                            })
                            .test_id("image-pyramid-not-now"),
                        )
                        .child(
                            small_button("Make the Pyramid", Kind::Primary, fits, move || {
                                make(&make_wb, &make_doc)
                            })
                            .test_id("image-pyramid-make"),
                        ),
                )
        }
        State::Making(n) => view().child(small(
            format!(
                "Making the pyramid for {}… The picture sharpens as it is ready.",
                if n == 1 {
                    "1 channel".to_string()
                } else {
                    format!("{n} channels")
                }
            ),
            false,
        )),
        State::Failed(err) => view().child(
            text(format!("The pyramid couldn’t be made: {err}"))
                .text_size(move || px(look::small()))
                .text_color(p.err),
        ),
        // The real size and time, recorded (question 545), until OK.
        State::Made { bytes, seconds } => {
            let ok_doc = doc.clone();
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_8))
                .child(
                    small(
                        format!(
                            "Pyramid made for showing: {}, in {}.",
                            size(bytes).trim_start_matches("about "),
                            took(seconds)
                        ),
                        false,
                    )
                    .flex_1(),
                )
                .child(
                    small_button("OK", Kind::Plain, true, move || {
                        ok_doc.pyramid.state.set(State::Quiet)
                    })
                    .test_id("image-pyramid-ok"),
                )
        }
        State::Quiet | State::NotNow => return None,
    };
    Some(
        look::float_surface()
            .absolute()
            .top(px(look::GAP_12))
            .left(px(look::GAP_12))
            .max_w(px(520.0))
            .p(px(look::GAP_12))
            .test_id("image-pyramid")
            .child(body),
    )
}

/// Zoomed in: the field small in the corner with the part shown, and the
/// tiles still being read (tracked).
pub fn map(wb: &Workbench, doc: &Doc) -> Option<View> {
    let g = iv::geo(doc)?;
    if g.pw <= g.cw + 1.0 && g.ph <= g.ch + 1.0 {
        return None;
    }
    let opened = doc.opened.get()?;
    let (fw, fh) = (
        f64::from(opened.field.width.max(1)),
        f64::from(opened.field.height.max(1)),
    );
    let w = 150.0_f64;
    let h = (w * fh / fw).round();
    let k = w / (fw * g.zoom);
    // The canvas over the picture, in the map's points.
    let (x0, y0) = ((-g.left * k).max(0.0), (-g.top * k).max(0.0));
    let (x1, y1) = (((g.cw - g.left) * k).min(w), ((g.ch - g.top) * k).min(h));
    let markup = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w:.0}" height="{h:.0}" viewBox="0 0 {w:.0} {h:.0}"><rect x="{x0:.1}" y="{y0:.1}" width="{:.1}" height="{:.1}" fill="none" stroke="#ffd84d" stroke-width="1.6"/></svg>"##,
        (x1 - x0).max(2.0),
        (y1 - y0).max(2.0)
    );
    let picture = super::small::small_view(wb, opened.source.clone(), w as f32, None);
    let tiles = wb.images.tiles.clone();
    // Its own redraw, as tiles land: the map itself isn't rebuilt.
    let reading = dynamic(move || {
        let _ = tiles.arrived.get();
        let n = tiles.in_flight();
        (n > 0).then(|| {
            text(format!(
                "Reading {n} {}…",
                if n == 1 { "tile" } else { "tiles" }
            ))
            .text_size(move || px(look::small()))
            .text_color(rgba(0xfffffff2))
            .px(px(6.0))
            .py(px(2.0))
            .rounded(px(look::CONTROL_RADIUS))
            .bg(rgba(0x0000008c))
        })
    });
    let v = view()
        .absolute()
        .bottom(px(look::GAP_12))
        .right(px(look::GAP_12))
        .gap(px(look::GAP_4))
        .items_end()
        .test_id("image-map")
        .child(reading);
    Some(
        v.child(
            view()
                .relative()
                .w(px(w as f32))
                .h(px(h as f32))
                .border(px(1.0))
                .border_color(rgba(0xffffff66))
                .overflow_hidden()
                .child(picture)
                .child(
                    view().absolute().top(px(0.0)).left(px(0.0)).child(
                        svg(ImageSrc::svg_markup(&markup))
                            .w(px(w as f32))
                            .h(px(h as f32)),
                    ),
                ),
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_times_read_as_estimates() {
        assert_eq!(size(1_100_000_000), "about 1.1 GB");
        assert_eq!(size(390_000), "about 1 MB");
        assert_eq!(time(360.0), "about 6 minutes");
        assert_eq!(time(30.0), "about a minute");
        assert_eq!(took(0.4), "1 second");
        assert_eq!(took(41.2), "41 seconds");
        assert_eq!(took(360.0), "6 minutes");
    }

    #[test]
    fn channels_turned_off_leave_the_question() {
        let ask = State::Ask {
            channels: vec![0, 1, 2, 3],
            bytes: 400,
            seconds: 8.0,
        };
        assert_eq!(
            drop_channels(ask.clone(), &[1, 3, 9]),
            State::Ask {
                channels: vec![0, 2],
                bytes: 200,
                seconds: 4.0
            }
        );
        assert_eq!(drop_channels(ask, &[0, 1, 2, 3]), State::Quiet);
        assert_eq!(drop_channels(State::NotNow, &[0]), State::NotNow);
    }
}
