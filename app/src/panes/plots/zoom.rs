//! The large plot view's state: opening, stepping, sizing and fitting.

use super::*;

const MIN_ZOOM: Size<Pixels> = size(px(720.), px(340.));
const MAX_ZOOM_SHARE: f32 = 0.96;

#[derive(Clone, Copy)]
pub(super) enum ResizeSide {
    Leading,
    Fixed,
    Trailing,
}

pub(super) type ZoomEdge = (ResizeSide, ResizeSide);

#[derive(Clone, Copy)]
pub(super) struct ZoomDrag {
    start: Point<Pixels>,
    bounds: Bounds<Pixels>,
    edge: Option<ZoomEdge>,
}

fn zoom_card_size(card: Size<Pixels>, viewport: Size<Pixels>) -> Size<Pixels> {
    let max = size(
        viewport.width * MAX_ZOOM_SHARE,
        viewport.height * MAX_ZOOM_SHARE,
    );
    size(
        card.width.clamp(MIN_ZOOM.width.min(max.width), max.width),
        card.height
            .clamp(MIN_ZOOM.height.min(max.height), max.height),
    )
}

fn center_zoom(card: Size<Pixels>, viewport: Size<Pixels>) -> Point<Pixels> {
    point(
        (viewport.width - card.width) / 2.,
        (viewport.height - card.height) / 2.,
    )
}

fn clamp_zoom_origin(
    origin: Point<Pixels>,
    card: Size<Pixels>,
    viewport: Size<Pixels>,
) -> Point<Pixels> {
    point(
        origin.x.clamp(px(0.), viewport.width - card.width),
        origin.y.clamp(px(0.), viewport.height - card.height),
    )
}

/// Move the grabbed side without moving the opposite side.
fn resize_zoom_axis(
    start: Pixels,
    length: Pixels,
    delta: Pixels,
    viewport: Pixels,
    minimum: Pixels,
    side: ResizeSide,
) -> (Pixels, Pixels) {
    let max = viewport * MAX_ZOOM_SHARE;
    match side {
        ResizeSide::Leading => {
            let end = start + length;
            let limit = max.min(end);
            let length = (length - delta).clamp(minimum.min(limit), limit);
            (end - length, length)
        }
        ResizeSide::Fixed => (start, length),
        ResizeSide::Trailing => {
            let limit = max.min(viewport - start);
            (start, (length + delta).clamp(minimum.min(limit), limit))
        }
    }
}

impl ZoomDrag {
    fn bounds_at(self, pointer: Point<Pixels>, viewport: Size<Pixels>) -> Bounds<Pixels> {
        let delta = pointer - self.start;
        let card = zoom_card_size(self.bounds.size, viewport);
        let origin = clamp_zoom_origin(self.bounds.origin, card, viewport);
        let Some((horizontal, vertical)) = self.edge else {
            return Bounds {
                origin: clamp_zoom_origin(origin + delta, card, viewport),
                size: card,
            };
        };
        let (x, width) = resize_zoom_axis(
            origin.x,
            card.width,
            delta.x,
            viewport.width,
            MIN_ZOOM.width,
            horizontal,
        );
        let (y, height) = resize_zoom_axis(
            origin.y,
            card.height,
            delta.y,
            viewport.height,
            MIN_ZOOM.height,
            vertical,
        );
        Bounds {
            origin: point(x, y),
            size: size(width, height),
        }
    }
}

impl Zoom {
    pub(super) fn bounds(&self, viewport: Size<Pixels>) -> Bounds<Pixels> {
        let card = zoom_card_size(self.size, viewport);
        Bounds {
            origin: clamp_zoom_origin(center_zoom(card, viewport) + self.offset, card, viewport),
            size: card,
        }
    }

    pub(super) fn begin_drag(
        &mut self,
        start: Point<Pixels>,
        viewport: Size<Pixels>,
        edge: Option<ZoomEdge>,
    ) {
        self.drag = Some(ZoomDrag {
            start,
            bounds: self.bounds(viewport),
            edge,
        });
    }
}

impl Workbench {
    /// The plots the large view steps through, and the one it shows.
    pub(super) fn zoom_plots(&self) -> (Vec<&PlotItem>, Option<usize>) {
        match self
            .plot_history
            .zoom
            .as_ref()
            .and_then(|z| z.only.as_ref())
        {
            Some((items, at)) => (items.iter().collect(), Some(*at)),
            None => {
                let (mut items, _) = self.plots_now();
                let at = self.plot_history.zoom.as_ref().and_then(|zoom| {
                    items
                        .iter()
                        .position(|item| item.key == zoom.key)
                        .or_else(|| {
                            let item = zoom.retained.as_ref()?;
                            items.push(item);
                            Some(items.len() - 1)
                        })
                });
                (items, at)
            }
        }
    }

    /// The plots under notebook cell `ix`, as `PlotItem`s: of its latest
    /// run, else as saved in the file.
    fn cell_plots(&self, ix: usize) -> Vec<PlotItem> {
        let Some(open) = self.open.as_ref() else {
            return Vec::new();
        };
        let Some(cell) = open.notebook.cells.get(ix) else {
            return Vec::new();
        };
        let run = open
            .cell_runs
            .get(&cell.id)
            .and_then(|id| self.runs.get(id).map(|run| (id, run)));
        let (outputs, run_id, session) = match run {
            Some((id, run)) => (&run.outputs, id.clone(), run.session.clone()),
            None => (&cell.outputs, format!("saved-{}", cell.id), String::new()),
        };
        let place = Some((open.notebook.path.clone(), cell.id.clone()));
        outputs
            .iter()
            .filter(|o| {
                matches!(
                    o["output_type"].as_str(),
                    Some("display_data" | "execute_result")
                )
            })
            .filter_map(|o| {
                plot_item(
                    &run_id,
                    &session,
                    now_ms(),
                    false,
                    place.clone(),
                    None,
                    &o["data"],
                )
            })
            .collect()
    }

    /// Opens a plot under notebook cell `ix` large, to save it.
    pub(crate) fn open_cell_plot(
        &mut self,
        ix: usize,
        key: &str,
        bounds_key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let items = self.cell_plots(ix);
        let Some(at) = items.iter().position(|p| plot_key(&p.value) == key) else {
            return;
        };
        let picture = self
            .plot_history
            .image_bounds
            .borrow()
            .get(bounds_key)
            .copied();
        self.open_zoom_on(Some((items, at)), picture, window, cx);
    }

    /// The large view's previous or next plot.
    pub(super) fn step_zoom(&mut self, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        match self.plot_history.zoom.as_mut().and_then(|z| z.only.take()) {
            Some((items, at)) => {
                let to = (at as isize + by).clamp(0, items.len() as isize - 1) as usize;
                self.open_zoom_on(Some((items, to)), None, window, cx);
            }
            None => {
                let (items, at) = self.zoom_plots();
                let Some(at) = at else { return };
                let to = (at as isize + by).clamp(0, items.len() as isize - 1) as usize;
                self.plot_history.picked = Some(items[to].key.clone());
                self.open_zoom(window, cx);
            }
        }
    }

    /// Opens the plot in front large, asking its session whether it can
    /// draw it again at any size.
    pub(crate) fn open_zoom(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_zoom_on(None, None, window, cx);
    }

    /// Opens the original PNG when the Guide's live plot is not in history.
    pub(crate) fn open_saved_plot_png(
        &mut self,
        file: String,
        mtime_ms: Option<i64>,
        bytes: Vec<u8>,
        dimensions: (u32, u32),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let item = PlotItem {
            key: file,
            run: String::new(),
            session: String::new(),
            ts_ms: mtime_ms.unwrap_or_else(now_ms),
            exact: true,
            cell: None,
            by: None,
            journal_code: None,
            mime: "image/png".into(),
            value: Value::Null,
            saved_png: Some(Arc::new(Image::from_bytes(ImageFormat::Png, bytes))),
        };
        let (width, height) = (dimensions.0 as f32, dimensions.1 as f32);
        let scale = (614. / width).min(461. / height).min(1.);
        let picture = size(px(width * scale), px(height * scale));
        self.open_zoom_on(Some((vec![item], 0)), Some(picture), window, cx);
    }

    pub(super) fn open_zoom_on(
        &mut self,
        only: Option<(Vec<PlotItem>, usize)>,
        source_picture: Option<Size<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (item, image, index, name) = {
            let (list, at) = match &only {
                Some((items, at)) => (items.iter().collect::<Vec<_>>(), Some(*at)),
                None => self.plots_now(),
            };
            let Some(at) = at else {
                return;
            };
            let item = list[at].clone();
            let (image, index) = redraw_target(&item, &list);
            let name = plot_name(&item, &list);
            (item, image, index, name)
        };
        let project = self.project.as_deref().unwrap_or_default();
        let folder = crate::prefs::plot_folder(&self.host(), project)
            .unwrap_or_else(|| format!("{}/{FOLDER}", project.trim_end_matches('/')));
        let format = plain_formats(&item.mime)[0];
        let (unit, dpi) = crate::prefs::plot_export(&self.host(), project);
        let picture = source_picture
            .or_else(|| {
                self.plot_history
                    .image_bounds
                    .borrow()
                    .get(&plot_key(&item.value))
                    .copied()
            })
            .unwrap_or(size(px(614.), px(461.)));
        let previous = self.plot_history.zoom.as_ref();
        let card_size = previous.map_or_else(
            || {
                size(
                    picture.width + px(2. * look::PANE_PAD_X),
                    picture.height + px(256.),
                )
            },
            |zoom| zoom.size,
        );
        let offset = previous.map_or(point(px(0.), px(0.)), |zoom| zoom.offset);
        let physical = match self.plot_history.sizing {
            PlotSizing::Fixed { width, height, .. } => (width, height),
            PlotSizing::Fit => window_inches(
                f64::from(f32::from(picture.width)),
                f64::from(f32::from(picture.height)),
            ),
        };
        let width = cx.new(|cx| {
            InputState::new(window, cx).default_value(dimension_text(physical.0, unit, dpi))
        });
        let height = cx.new(|cx| {
            InputState::new(window, cx).default_value(dimension_text(physical.1, unit, dpi))
        });
        let dpi_input = cx.new(|cx| InputState::new(window, cx).default_value(dpi.to_string()));
        let name = cx.new(|cx| {
            InputState::new(window, cx).default_value(format!("{name}.{}", extension(format)))
        });
        let mut subscriptions = Vec::new();
        for input in [&width, &height] {
            subscriptions.push(cx.subscribe_in(
                input,
                window,
                |this, _, event: &InputEvent, window, cx| {
                    if matches!(event, InputEvent::Change) {
                        this.zoom_dimensions_changed(window, cx);
                    }
                },
            ));
        }
        subscriptions.push(cx.subscribe_in(
            &dpi_input,
            window,
            |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::Change) {
                    this.zoom_dpi_changed(window, cx);
                }
            },
        ));
        let saved = item.saved_png.is_some();
        self.plot_history.zoom = Some(Zoom {
            redraw: saved.then(|| PlotRedraw {
                can: false,
                reason: Some("this figure is a saved PNG".into()),
                png: None,
            }),
            key: item.key.clone(),
            retained: only.is_none().then(|| item.clone()),
            preview: only.is_none().then(|| self.fitted_image(&item)).flatten(),
            preview_note: None,
            room: Rc::new(Cell::new(None)),
            fitting: None,
            size: card_size,
            offset,
            drag: None,
            initial_picture: Some(picture),
            follow: matches!(self.plot_history.sizing, PlotSizing::Fit),
            redraw_preview: !saved,
            save_recipe: !saved && crate::prefs::plot_recipe(),
            unit,
            units_open: false,
            rasterize: self
                .project
                .as_ref()
                .is_some_and(|project| crate::prefs::plot_rasterize(&self.host(), project)),
            settings: crate::prefs::plot_settings_shown(),
            physical,
            folder,
            folder_dialog: None,
            _subscriptions: subscriptions,
            format,
            width,
            height,
            name,
            dpi,
            dpi_input,
            note: None,
            replace: None,
            working: false,
            only,
        });
        if saved {
            cx.notify();
            return;
        }
        let Some(daemon) = self.daemon() else {
            if let Some(zoom) = &mut self.plot_history.zoom {
                zoom.redraw = Some(PlotRedraw {
                    can: false,
                    reason: Some("reconnect to redraw this plot".into()),
                    png: None,
                });
                zoom.redraw_preview = false;
            }
            cx.notify();
            return;
        };
        let asked = daemon.call::<PlotRedraw>(Call::RedrawPlot {
            session: item.session.clone(),
            run: item.run.clone(),
            image,
            index,
            file: None,
            format: String::new(),
            width: 0.,
            height: 0.,
            dpi: 0,
            show: false,
            rasterize: false,
        });
        let room = self.plot_history.zoom.as_ref().unwrap().room.clone();
        cx.spawn_in(window, async move |this, cx| {
            let answer = asked.await.unwrap_or_else(|err| PlotRedraw {
                can: false,
                reason: Some(format!("{err:#}")),
                png: None,
            });
            this.update_in(cx, |this, window, cx| {
                let Some(zoom) = this.plot_history.zoom.as_mut() else {
                    return;
                };
                if !Rc::ptr_eq(&zoom.room, &room) {
                    return;
                }
                let can_redraw = answer.can;
                zoom.redraw_preview &= answer.can;
                zoom.redraw = Some(answer);
                if can_redraw {
                    this.set_zoom_format("png", window, cx);
                }
                this.fit_zoom(room, cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }
    pub(crate) fn dismiss_zoom_units(&mut self) -> bool {
        self.plot_history
            .zoom
            .as_mut()
            .is_some_and(|zoom| std::mem::take(&mut zoom.units_open))
    }

    pub(super) fn sync_zoom_dimensions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(zoom) = &mut self.plot_history.zoom else {
            return;
        };
        let width = dimension_text(zoom.physical.0, zoom.unit, zoom.dpi);
        let height = dimension_text(zoom.physical.1, zoom.unit, zoom.dpi);
        if zoom.width.read(cx).value().as_str() != width {
            zoom.width
                .update(cx, |input, cx| input.set_value(width, window, cx));
        }
        if zoom.height.read(cx).value().as_str() != height {
            zoom.height
                .update(cx, |input, cx| input.set_value(height, window, cx));
        }
        cx.notify();
    }

    pub(super) fn remember_zoom_sizing(&mut self, cx: &mut Context<Self>) {
        let Some(zoom) = &self.plot_history.zoom else {
            return;
        };
        let sizing = if zoom.follow {
            PlotSizing::Fit
        } else {
            PlotSizing::Fixed {
                width: zoom.physical.0,
                height: zoom.physical.1,
                dpi: zoom.dpi,
            }
        };
        if let Some(project) = &self.project {
            crate::prefs::save_plot_sizing(&self.host(), project, sizing);
            crate::prefs::save_plot_export(&self.host(), project, zoom.unit, zoom.dpi);
        }
        self.plot_history.sizing = sizing;
        cx.notify();
    }

    fn zoom_dimensions_changed(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let Some(zoom) = &mut self.plot_history.zoom else {
            return;
        };
        let width = zoom.width.read(cx).value().to_string();
        let height = zoom.height.read(cx).value().to_string();
        // Programmatic conversions and follow-window updates emit Change too.
        if width == dimension_text(zoom.physical.0, zoom.unit, zoom.dpi)
            && height == dimension_text(zoom.physical.1, zoom.unit, zoom.dpi)
        {
            return;
        }
        zoom.follow = false;
        if let Some((width, height)) = width
            .trim()
            .parse::<f64>()
            .ok()
            .zip(height.trim().parse::<f64>().ok())
        {
            let physical = (
                zoom.unit.inches(width, zoom.dpi),
                zoom.unit.inches(height, zoom.dpi),
            );
            if (PlotSizing::Fixed {
                width: physical.0,
                height: physical.1,
                dpi: zoom.dpi,
            })
            .pixels()
            .is_some()
            {
                zoom.physical = physical;
                self.remember_zoom_sizing(cx);
            }
        }
        cx.notify();
    }

    fn zoom_dpi_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(zoom) = &mut self.plot_history.zoom else {
            return;
        };
        let Ok(dpi) = zoom.dpi_input.read(cx).value().trim().parse::<u32>() else {
            return;
        };
        if dpi == 0 || dpi > 30000 || dpi == zoom.dpi {
            return;
        }
        zoom.dpi = dpi;
        self.sync_zoom_dimensions(window, cx);
        self.remember_zoom_sizing(cx);
    }

    /// One request at a time. Resizes during a render are coalesced, and an
    /// obsolete reply never replaces the plot in the current preview.
    pub(super) fn fit_zoom(&mut self, room: Rc<Cell<Option<PreviewSize>>>, cx: &mut Context<Self>) {
        let (list, at) = self.zoom_plots();
        let Some(item) = at.map(|at| list[at]) else {
            return;
        };
        let (image, index) = redraw_target(item, &list);
        let (session, run) = (item.session.clone(), item.run.clone());
        let Some(daemon) = self.daemon() else {
            return;
        };
        let generation = self.generation;
        let Some(zoom) = self.plot_history.zoom.as_mut() else {
            return;
        };
        if !Rc::ptr_eq(&zoom.room, &room)
            || room.get().is_none()
            || zoom.fitting.is_some()
            || !zoom.redraw_preview
            // Until the window is resized the picture keeps its original
            // pixels, so it looks exactly as it did before zooming.
            || zoom.initial_picture.is_some()
            || !zoom.redraw.as_ref().is_some_and(|r| r.can)
        {
            return;
        }
        zoom.preview_note = Some("Waiting for the preview size to settle…".into());
        zoom.fitting = Some(cx.spawn(async move |this, cx| {
            loop {
                let Some(size) = room.get() else {
                    return;
                };
                cx.background_executor().timer(FIT_DELAY).await;
                if room.get() != Some(size) {
                    continue;
                }
                let current = this.update(cx, |this, cx| {
                    if this.generation != generation {
                        return false;
                    }
                    let Some(zoom) = this.plot_history.zoom.as_mut() else {
                        return false;
                    };
                    if !Rc::ptr_eq(&zoom.room, &room) || !zoom.redraw_preview {
                        return false;
                    }
                    zoom.preview_note = Some("Redrawing preview…".into());
                    cx.notify();
                    true
                });
                if !matches!(current, Ok(true)) {
                    return;
                }
                let answer = daemon
                    .call::<PlotRedraw>(Call::RedrawPlot {
                        session: session.clone(),
                        run: run.clone(),
                        image: image.clone(),
                        index,
                        file: None,
                        format: String::new(),
                        width: size.width / f64::from(POINTS),
                        height: size.height / f64::from(POINTS),
                        dpi: size.dpi,
                        show: true,
                        rasterize: false,
                    })
                    .await;
                let again = this
                    .update(cx, |this, cx| {
                        if this.generation != generation {
                            return false;
                        }
                        let Some(zoom) = this.plot_history.zoom.as_mut() else {
                            return false;
                        };
                        if !Rc::ptr_eq(&zoom.room, &room) || !zoom.redraw_preview {
                            return false;
                        }
                        if room.get() != Some(size) {
                            return true;
                        }
                        let preview = answer.and_then(|reply| {
                            if !reply.can {
                                zoom.redraw_preview = false;
                                zoom.redraw = Some(reply.clone());
                            }
                            let png = reply.png.ok_or_else(|| {
                                anyhow::anyhow!(
                                    "{}",
                                    reply
                                        .reason
                                        .as_deref()
                                        .unwrap_or("no redrawn image was returned")
                                )
                            })?;
                            let bytes = sandhill_proto::decode_base64(png.trim())?;
                            Ok(Arc::new(Image::from_bytes(ImageFormat::Png, bytes)))
                        });
                        match preview {
                            Ok(image) => {
                                zoom.preview = Some(image);
                                zoom.preview_note = None;
                            }
                            Err(err) => {
                                zoom.preview_note = Some(format!("Preview unchanged: {err:#}"))
                            }
                        }
                        zoom.fitting = None;
                        cx.notify();
                        false
                    })
                    .unwrap_or(false);
                if !again {
                    break;
                }
            }
        }));
    }

    pub(super) fn zoom_room_watcher(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let room = self.plot_history.zoom.as_ref().unwrap().room.clone();
        let this = cx.weak_entity();
        let sizing = PlotSizing::Fit;
        let drag_this = this.clone();
        canvas(
            move |bounds, window, cx| {
                let size = PreviewSize {
                    width: f64::from(f32::from(bounds.size.width)),
                    height: f64::from(f32::from(bounds.size.height)),
                    dpi: (POINTS * window.scale_factor().clamp(1., 4.)).round() as u32,
                };
                if (matches!(sizing, PlotSizing::Fit)
                    && (size.width < f64::from(MIN_FIT) || size.height < f64::from(MIN_FIT)))
                    || !preview_size_changed(room.get(), size, sizing)
                {
                    return;
                }
                room.set(Some(size));
                let (this, room) = (this.clone(), room.clone());
                window.defer(cx, move |window, cx| {
                    this.update(cx, |this, cx| {
                        if let Some(zoom) = &mut this.plot_history.zoom
                            && Rc::ptr_eq(&zoom.room, &room)
                            && zoom.follow
                        {
                            zoom.physical = window_inches(size.width, size.height);
                            this.sync_zoom_dimensions(window, cx);
                        }
                        this.fit_zoom(room, cx);
                        cx.notify();
                    })
                    .ok();
                });
            },
            move |_, _, window, _| {
                let this = drag_this.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase != DispatchPhase::Capture {
                        return;
                    }
                    this.update(cx, |this, cx| {
                        let Some(zoom) = this.plot_history.zoom.as_mut() else {
                            return;
                        };
                        let Some(drag) = zoom.drag else {
                            return;
                        };
                        if !event.dragging() {
                            zoom.drag = None;
                            return;
                        }
                        let viewport = window.viewport_size();
                        let bounds = drag.bounds_at(event.position, viewport);
                        if drag.edge.is_some() && bounds.size != zoom_card_size(zoom.size, viewport)
                        {
                            zoom.size = bounds.size;
                            zoom.initial_picture = None;
                        }
                        zoom.offset = bounds.origin - center_zoom(bounds.size, viewport);
                        cx.stop_propagation();
                        cx.notify();
                    })
                    .ok();
                });
                let this = drag_this;
                window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                        this.update(cx, |this, cx| {
                            if let Some(zoom) = this.plot_history.zoom.as_mut()
                                && zoom.drag.take().is_some()
                            {
                                cx.stop_propagation();
                                cx.notify();
                            }
                        })
                        .ok();
                    }
                });
            },
        )
        .absolute()
        .inset_0()
    }

    pub(super) fn set_zoom_format(
        &mut self,
        format: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(zoom) = self.plot_history.zoom.as_mut() else {
            return;
        };
        zoom.format = format;
        zoom.replace = None;
        // The typed name takes the new extension.
        let typed = zoom.name.read(cx).value().to_string();
        let stem = match typed.rsplit_once('.') {
            Some((stem, ext)) if !ext.contains('/') => stem.to_string(),
            _ => typed,
        };
        let renamed = format!("{stem}.{}", extension(format));
        zoom.name
            .update(cx, |i, cx| i.set_value(renamed, window, cx));
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::ResizeSide::{Fixed, Leading, Trailing};
    use super::ZoomDrag;
    use gpui_kit::{Bounds, Pixels, point, px, size};

    const CARD: Bounds<Pixels> = Bounds {
        origin: point(px(180.), px(210.)),
        size: size(px(850.), px(500.)),
    };

    #[test]
    fn zoom_resizes_on_all_edges_and_corners() {
        let viewport = size(px(1250.), px(1000.));
        let start = point(px(500.), px(600.));
        let pointer = start + point(px(30.), px(20.));
        let cases = [
            ((Leading, Leading), (210., 230., 820., 480.)),
            ((Fixed, Leading), (180., 230., 850., 480.)),
            ((Trailing, Leading), (180., 230., 880., 480.)),
            ((Trailing, Fixed), (180., 210., 880., 500.)),
            ((Trailing, Trailing), (180., 210., 880., 520.)),
            ((Fixed, Trailing), (180., 210., 850., 520.)),
            ((Leading, Trailing), (210., 210., 820., 520.)),
            ((Leading, Fixed), (210., 210., 820., 500.)),
        ];
        for (edge, (x, y, width, height)) in cases {
            let drag = ZoomDrag {
                start,
                bounds: CARD,
                edge: Some(edge),
            };
            let bounds = drag.bounds_at(pointer, viewport);
            assert_eq!(bounds.origin, point(px(x), px(y)));
            assert_eq!(bounds.size, size(px(width), px(height)));
        }
    }

    #[test]
    fn zoom_resize_keeps_the_minimum_size_and_stops_at_the_window() {
        let viewport = size(px(1250.), px(1000.));
        let drag = ZoomDrag {
            start: point(px(180.), px(210.)),
            bounds: CARD,
            edge: Some((Leading, Leading)),
        };
        let smallest = drag.bounds_at(point(px(3000.), px(3000.)), viewport);
        assert_eq!(smallest.origin, point(px(310.), px(370.)));
        assert_eq!(smallest.size, size(px(720.), px(340.)));
        let largest = drag.bounds_at(point(px(-3000.), px(-3000.)), viewport);
        assert_eq!(largest.origin, point(px(0.), px(0.)));
        assert_eq!(largest.size, size(px(1030.), px(710.)));

        let drag = ZoomDrag {
            start: point(px(1030.), px(710.)),
            edge: Some((Trailing, Trailing)),
            ..drag
        };
        let largest = drag.bounds_at(point(px(3000.), px(3000.)), viewport);
        assert_eq!(largest.origin, CARD.origin);
        assert_eq!(largest.size, size(px(1070.), px(790.)));

        // A viewport smaller than the minimum still fits the popup.
        let small_viewport = size(px(500.), px(250.));
        let small = drag.bounds_at(point(px(3000.), px(3000.)), small_viewport);
        assert_eq!(small.origin, point(px(20.), px(10.)));
        assert_eq!(small.size, size(px(480.), px(240.)));
    }

    #[test]
    fn zoom_move_keeps_all_handles_inside_the_window() {
        let viewport = size(px(1250.), px(1000.));
        let drag = ZoomDrag {
            start: CARD.origin,
            bounds: CARD,
            edge: None,
        };
        let low = drag.bounds_at(point(px(-3000.), px(-3000.)), viewport);
        let high = drag.bounds_at(point(px(3000.), px(3000.)), viewport);
        assert_eq!(low.origin, point(px(0.), px(0.)));
        assert_eq!(high.origin, point(px(400.), px(500.)));
        assert_eq!(low.size, CARD.size);
        assert_eq!(high.size, CARD.size);
    }
}
