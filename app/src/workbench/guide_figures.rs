//! Small thumbnails of saved Guide figures, read from the project's daemon.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::io::Cursor;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::*;
use image::{DynamicImage, Frame, ImageDecoder, codecs::png::PngDecoder};
use sandhill_proto::{Call, FileBytes, GuidedStep, GuidedStepId};

use super::{Link, Workbench};
use crate::editor::md_images::{MAX_PIXELS, read_file};
use crate::look;
use crate::quick::guided::{open_step, step};

struct Thumbnail {
    image: Arc<RenderImage>,
    mtime_ms: Option<i64>,
}

// A present key with no image is in flight or unavailable; neither case
// should enqueue the same read on each render.
type StepCache = RefCell<HashMap<String, Option<Thumbnail>>>;

#[derive(Default)]
pub(super) struct Cache {
    steps: RefCell<HashMap<GuidedStepId, Rc<StepCache>>>,
    stale_previews: HashSet<String>,
}

impl Cache {
    pub(super) fn clear_thumbnails(&mut self) -> bool {
        let steps = self.steps.get_mut();
        let changed = !steps.is_empty();
        steps.clear();
        changed
    }

    pub(super) fn clear(&mut self) {
        self.clear_thumbnails();
        self.stale_previews.clear();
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
        if self.guide_figures.steps.get_mut().remove(&id).is_some() {
            cx.notify();
        }
        let (Some(project), Some(analysis)) = (
            self.project.as_deref(),
            self.quick.as_ref().and_then(|q| q.analysis.as_ref()),
        ) else {
            return;
        };
        let Some(step) = step(analysis, id) else {
            return;
        };
        let previews = &self.previews;
        self.guide_figures.stale_previews.extend(
            step.figures
                .iter()
                .filter_map(|figure| figure_path(project, &figure.file))
                .filter(|path| previews.contains_key(path)),
        );
    }

    pub(crate) fn open_saved_guide_figure(
        &mut self,
        id: GuidedStepId,
        file: String,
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
        cx.spawn(async move |this, cx| {
            // An already displayed thumbnail may outlive a file removed outside Sandhill.
            let metadata = daemon
                .call::<FileBytes>(Call::ReadBytes {
                    path: path.clone(),
                    offset: 0,
                    limit: Some(0),
                })
                .await;
            this.update(cx, |this, cx| {
                let Some(cache) = pending.upgrade() else {
                    return;
                };
                let mut entries = cache.borrow_mut();
                let Some(Some(cached)) = entries.get(&file) else {
                    return;
                };
                let metadata = match metadata {
                    Ok(metadata) if metadata.size > 0 => metadata,
                    _ => {
                        entries.insert(file, None);
                        cx.notify();
                        return;
                    }
                };
                if this.guide_active()
                    && this
                        .quick
                        .as_ref()
                        .and_then(|q| open_step(q.analysis.as_ref()?, q.step_open))
                        == Some(id)
                {
                    let changed = cached.mtime_ms != Some(metadata.mtime_ms);
                    if changed {
                        entries.remove(&file);
                    }
                    drop(entries);
                    let stale = this.guide_figures.stale_previews.remove(&path);
                    if changed || stale {
                        this.close_tab(&path, cx);
                    }
                    this.open_file(file, cx);
                }
            })
            .ok();
        })
        .detach();
    }
}
