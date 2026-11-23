//! Small thumbnails of saved Guide figures, read from the project's daemon.

use std::cell::RefCell;
use std::collections::HashMap;
use std::io::Cursor;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::*;
use image::{DynamicImage, Frame, ImageDecoder, codecs::png::PngDecoder};
use sandhill_proto::{GuidedStep, GuidedStepId, QuickResult};

use super::{Link, Workbench};
use crate::editor::md_images::{MAX_PIXELS, read_file};
use crate::look;
use crate::quick::guided::open_step;

struct Thumbnail {
    image: Arc<RenderImage>,
    mtime_ms: Option<i64>,
}

// A present key with no image is in flight or unavailable; neither case
// should enqueue the same read on each render.
type StepCache = RefCell<HashMap<String, Option<Thumbnail>>>;

struct FigureRun {
    run: String,
    files: Vec<String>,
}

#[derive(Default)]
pub(super) struct Cache {
    steps: RefCell<HashMap<GuidedStepId, Rc<StepCache>>>,
    runs: HashMap<GuidedStepId, Vec<FigureRun>>,
    opening: Option<Task<()>>,
}

impl Cache {
    pub(super) fn clear_thumbnails(&mut self) -> bool {
        self.opening = None;
        let steps = self.steps.get_mut();
        let changed = !steps.is_empty();
        steps.clear();
        changed
    }

    pub(super) fn clear(&mut self) {
        self.clear_thumbnails();
        self.runs.clear();
    }
}

fn figure_path(project: &str, file: &str) -> Option<String> {
    let tail = file.strip_prefix("results/figures/")?;
    (tail.ends_with(".png")
        && !tail.contains(['\\', '\0'])
        && tail.split('/').all(|part| !matches!(part, "" | "." | "..")))
    .then(|| format!("{project}/{file}"))
}

fn thumbnail(bytes: Vec<u8>, mtime_ms: Option<i64>) -> Option<Thumbnail> {
    let decoder = PngDecoder::new(Cursor::new(bytes)).ok()?;
    let (width, height) = decoder.dimensions();
    if u64::from(width) * u64::from(height) > MAX_PIXELS {
        return None;
    }
    let image = DynamicImage::from_decoder(decoder).ok()?.thumbnail(
        (look::GUIDE_FIGURE_MAX_WIDTH * 2.) as u32,
        (look::GUIDE_FIGURE_MAX_WIDTH * 2. / look::GUIDE_FIGURE_RATIO) as u32,
    );
    let mut frame = Frame::new(image.into_rgba8());
    for pixel in frame.buffer_mut().as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    Some(Thumbnail {
        image: Arc::new(RenderImage::new([frame])),
        mtime_ms,
    })
}

impl Workbench {
    pub(crate) fn sync_guide_figures(&self, step: &GuidedStep, cx: &mut Context<Self>) {
        if step.figures.is_empty() {
            return;
        }
        let (Some(project), Link::Ready(daemon)) = (self.project.as_deref(), &self.link) else {
            return;
        };
        let mut steps = self.guide_figures.steps.borrow_mut();
        let cache = steps.entry(step.id).or_default();
        let mut requests = Vec::new();
        let mut entries = cache.borrow_mut();
        for figure in &step.figures {
            if !entries.contains_key(&figure.file)
                && let Some(path) = figure_path(project, &figure.file)
            {
                entries.insert(figure.file.clone(), None);
                requests.push((figure.file.clone(), path));
            }
        }
        if requests.is_empty() {
            return;
        }
        let pending = Rc::downgrade(cache);
        drop(entries);
        drop(steps);
        let daemon = daemon.clone();
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            for (file, path) in requests {
                if pending.strong_count() == 0 {
                    break;
                }
                let image = match read_file(&daemon, path).await {
                    Ok((mtime, bytes)) => rt
                        .spawn_blocking(move || thumbnail(bytes, mtime))
                        .await
                        .ok()
                        .flatten(),
                    Err(_) => None,
                };
                let Some(cache) = pending.upgrade() else {
                    break;
                };
                cache.borrow_mut().insert(file, image);
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    pub(crate) fn guide_figure_image(
        &self,
        step: GuidedStepId,
        file: &str,
    ) -> Option<Arc<RenderImage>> {
        let steps = self.guide_figures.steps.borrow();
        let entries = steps.get(&step)?.borrow();
        Some(entries.get(file)?.as_ref()?.image.clone())
    }

    /// A rerun can replace a PNG without changing its name or metadata in the Guide.
    pub(crate) fn invalidate_guide_figures(&mut self, id: GuidedStepId, cx: &mut Context<Self>) {
        self.guide_figures.runs.remove(&id);
        if self.guide_figures.steps.get_mut().remove(&id).is_some() {
            cx.notify();
        }
    }

    pub(crate) fn remember_guide_figure_runs(&mut self, id: GuidedStepId, results: &[QuickResult]) {
        let runs = results
            .iter()
            .filter_map(|result| {
                Some(FigureRun {
                    run: result.plot_run.clone()?,
                    files: result.figures.iter().map(|f| f.file.clone()).collect(),
                })
            })
            .collect();
        self.guide_figures.runs.insert(id, runs);
    }

    fn guide_figure_plot(&self, id: GuidedStepId, file: &str) -> Option<&str> {
        let (run, index) = self
            .guide_figures
            .runs
            .get(&id)?
            .iter()
            .rev()
            .find_map(|run| {
                let index = run.files.iter().rposition(|name| name == file)?;
                Some((run, index))
            })?;
        self.plot_history
            .figure_plot_key(&run.run, index, run.files.len())
    }

    pub(crate) fn open_guide_figure(
        &mut self,
        id: GuidedStepId,
        file: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.guide_figures.opening = None;
        if let Some(key) = self.guide_figure_plot(id, &file) {
            self.plot_history.picked = Some(key.to_string());
            self.open_zoom(window, cx);
            return;
        }
        self.open_saved_guide_figure(id, file, window, cx);
    }

    fn open_saved_guide_figure(
        &mut self,
        id: GuidedStepId,
        file: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(path), Some(daemon)) = (
            self.project
                .as_deref()
                .and_then(|project| figure_path(project, &file)),
            self.daemon(),
        ) else {
            return;
        };
        let pending = {
            let steps = self.guide_figures.steps.borrow();
            let Some(cache) = steps.get(&id) else {
                return;
            };
            Rc::downgrade(cache)
        };
        self.guide_figures.opening = Some(cx.spawn_in(window, async move |this, cx| {
            let saved = read_file(&daemon, path)
                .await
                .ok()
                .and_then(|(mtime, bytes)| {
                    let (width, height) = PngDecoder::new(Cursor::new(bytes.as_slice()))
                        .ok()?
                        .dimensions();
                    (u64::from(width) * u64::from(height) <= MAX_PIXELS)
                        .then_some((mtime, bytes, width, height))
                });
            this.update_in(cx, |this, window, cx| {
                let Some(cache) = pending.upgrade() else {
                    return;
                };
                let mut entries = cache.borrow_mut();
                let Some(Some(cached)) = entries.get(&file) else {
                    return;
                };
                let (mtime, bytes, width, height) = match saved {
                    Some(saved) => saved,
                    _ => {
                        entries.insert(file, None);
                        cx.notify();
                        return;
                    }
                };
                if this.plot_history.zoom.is_none()
                    && this.guide_active()
                    && this
                        .quick
                        .as_ref()
                        .and_then(|q| open_step(q.analysis.as_ref()?, q.step_open))
                        == Some(id)
                {
                    if cached.mtime_ms != mtime {
                        entries.remove(&file);
                    }
                    drop(entries);
                    this.open_saved_plot_png(file, mtime, bytes, (width, height), window, cx);
                }
            })
            .ok();
        }));
    }
}
