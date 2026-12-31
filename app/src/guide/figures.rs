//! Saved Guide figures as thumbnails, read from the project's daemon
//! (`app/src/workbench/guide_figures.rs`). A finished step's figures fill
//! its column; a click opens the figure itself.
//!
//! Today's app decodes and shrinks each PNG; nsh's image view scales the
//! picture to its box, so the file is read whole (up to the same pixel
//! limit) and shown as a `data:` URL.

use std::collections::HashMap;

use base64::Engine as _;
use nsh_core::prelude::*;
use sandhill_proto::{Call, FileBytes, GuidedStep, GuidedStepId};

use crate::look::{self, palette};
use crate::workbench::Workbench;

/// The widest a figure's thumbnail is drawn, and its box's shape: two to
/// a row, each as wide as the step's middle column allows, up to the
/// size the Options… panel draws them (Juanjose, 2026-12-07, Q920,
/// replacing 280).
pub const FIGURE_MAX_WIDTH: f32 = 560.0;
pub const FIGURE_RATIO: f32 = 4.0 / 3.0;
/// Larger files are not read for a thumbnail.
const MAX_BYTES: u64 = 32 * 1024 * 1024;
/// One read's most.
const MAX_READ_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub enum Thumbnail {
    Loading,
    /// A `data:` URL, and the file's modification time.
    Ready(String, Option<i64>),
    Unavailable,
}

/// Each step's figures as read. A present key with no picture is in flight
/// or unavailable; neither is read again on the next drawing.
#[derive(Clone, Copy)]
pub struct Figures {
    pub steps: Signal<HashMap<GuidedStepId, HashMap<String, Thumbnail>>>,
}

impl Default for Figures {
    fn default() -> Self {
        Self::new()
    }
}

impl Figures {
    pub fn new() -> Self {
        Figures {
            steps: signal(HashMap::new()),
        }
    }

    pub fn clear(&self) {
        self.steps.set(HashMap::new());
    }

    /// A rerun can replace a PNG without changing its name or metadata in
    /// the Guide.
    pub fn invalidate(&self, id: GuidedStepId) {
        if self.steps.with_untracked(|s| s.contains_key(&id)) {
            self.steps.update(|s| {
                s.remove(&id);
            });
        }
    }

    /// The thumbnail of a step's figure, as read so far (tracked).
    pub fn get(&self, id: GuidedStepId, file: &str) -> Option<Thumbnail> {
        self.steps
            .with(|s| s.get(&id).and_then(|files| files.get(file).cloned()))
    }
}

/// A figure's path in the project, only for PNGs under `results/figures/`.
pub fn figure_path(project: &str, file: &str) -> Option<String> {
    let tail = file.strip_prefix("results/figures/")?;
    (tail.ends_with(".png")
        && !tail.contains(['\\', '\0'])
        && tail.split('/').all(|part| !matches!(part, "" | "." | "..")))
    .then(|| format!("{project}/{file}"))
}

/// A figure's preview in the project (`guided::figure_options`), only
/// for PNGs directly under `.sandhill/figure-preview/`.
pub fn preview_path(project: &str, file: &str) -> Option<String> {
    let tail = file.strip_prefix(".sandhill/figure-preview/")?;
    (tail.ends_with(".png") && !tail.contains(['/', '\\', '\0']) && tail != ".png")
        .then(|| format!("{project}/{file}"))
}

/// A saved figure or a preview, read whole as a `data:` URL.
pub async fn read_picture(
    daemon: &crate::daemon::Daemon,
    path: String,
) -> Result<String, &'static str> {
    let (_, bytes) = read_file(daemon, path).await?;
    if !png_size(&bytes).is_some_and(|(w, h)| u64::from(w) * u64::from(h) <= MAX_PIXELS) {
        return Err("Could not load image");
    }
    Ok(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}

/// Reads a file through the daemon in pieces, checking that it didn't
/// change between them.
async fn read_file(
    daemon: &crate::daemon::Daemon,
    path: String,
) -> Result<(Option<i64>, Vec<u8>), &'static str> {
    let before: FileBytes = daemon
        .call(Call::ReadBytes {
            path: path.clone(),
            offset: 0,
            limit: Some(0),
        })
        .await
        .map_err(|_| "Not found")?;
    if before.size > MAX_BYTES {
        return Err("Too large");
    }
    let mut bytes = Vec::with_capacity(before.size as usize);
    while (bytes.len() as u64) < before.size {
        let offset = bytes.len() as u64;
        let count = (before.size - offset).min(MAX_READ_BYTES);
        let chunk: FileBytes = daemon
            .call(Call::ReadBytes {
                path: path.clone(),
                offset,
                limit: Some(count),
            })
            .await
            .map_err(|_| "Could not load image")?;
        if chunk.offset != offset || chunk.size != before.size || chunk.mtime_ms != before.mtime_ms
        {
            return Err("Image changed");
        }
        let data = base64::engine::general_purpose::STANDARD
            .decode(chunk.data.trim())
            .map_err(|_| "Could not load image")?;
        if data.len() as u64 != count {
            return Err("Image changed");
        }
        bytes.extend_from_slice(&data);
    }
    Ok((Some(before.mtime_ms), bytes))
}

/// A PNG's width and height from its header, when it is a PNG.
/// A figure's picture as a thumbnail, or why it can't be one.
async fn thumbnail_of(daemon: &crate::daemon::Daemon, path: String) -> Thumbnail {
    match read_file(daemon, path).await {
        Ok((mtime, bytes))
            if png_size(&bytes).is_some_and(|(w, h)| u64::from(w) * u64::from(h) <= MAX_PIXELS) =>
        {
            Thumbnail::Ready(
                format!(
                    "data:image/png;base64,{}",
                    base64::engine::general_purpose::STANDARD.encode(bytes)
                ),
                mtime,
            )
        }
        _ => Thumbnail::Unavailable,
    }
}

fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 24 || &bytes[..8] != b"\x89PNG\r\n\x1a\n" || &bytes[12..16] != b"IHDR" {
        return None;
    }
    let width = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
    let height = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
    Some((width, height))
}

/// The largest picture read, as today's Markdown images allow.
const MAX_PIXELS: u64 = 32 * 1024 * 1024;

impl Workbench {
    /// Reads the step's figures not read yet.
    pub fn sync_guide_figures(&self, step: &GuidedStep) {
        if step.figures.is_empty() {
            return;
        }
        let (Some(project), Some(daemon)) = (self.project_path(), self.daemon()) else {
            return;
        };
        let figures = self.guide.figures;
        let id = step.id;
        let mut requests = Vec::new();
        figures.steps.with_untracked(|s| {
            let known = s.get(&id);
            for figure in &step.figures {
                if !known.is_some_and(|k| k.contains_key(&figure.file))
                    && let Some(path) = figure_path(&project, &figure.file)
                {
                    requests.push((figure.file.clone(), path));
                }
            }
        });
        if requests.is_empty() {
            return;
        }
        figures.steps.update(|s| {
            let entry = s.entry(id).or_default();
            for (file, _) in &requests {
                entry.insert(file.clone(), Thumbnail::Loading);
            }
        });
        self.task(async move {
            for (file, path) in requests {
                let picture = thumbnail_of(&daemon, path).await;
                // A step rerun since the read began starts again.
                if !figures.steps.with_untracked(|s| {
                    s.get(&id)
                        .is_some_and(|f| f.get(&file) == Some(&Thumbnail::Loading))
                }) {
                    continue;
                }
                figures.steps.update(|s| {
                    if let Some(files) = s.get_mut(&id) {
                        files.insert(file, picture);
                    }
                });
            }
        });
    }

    /// Reads a step's figures again, each picture shown until its new one
    /// has come: after Options…' Keep the figure is drawn anew under the
    /// same name. Emptying the step's pictures instead made the page draw
    /// twice in one turn and jump to its top (Juanjose, 2026-12-15: "滚动到
    /// 下面的图设置完参数确认后会自动跳到页面最上面").
    pub fn refresh_guide_figures(&self, id: GuidedStepId) {
        let (Some(project), Some(daemon)) = (self.project_path(), self.daemon()) else {
            return;
        };
        let figures = self.guide.figures;
        let files: Vec<(String, String)> = figures.steps.with_untracked(|s| {
            s.get(&id)
                .map(|files| {
                    files
                        .keys()
                        .filter_map(|file| {
                            figure_path(&project, file).map(|path| (file.clone(), path))
                        })
                        .collect()
                })
                .unwrap_or_default()
        });
        if files.is_empty() {
            return;
        }
        self.task(async move {
            for (file, path) in files {
                let picture = thumbnail_of(&daemon, path).await;
                figures.steps.update(|s| {
                    if let Some(files) = s.get_mut(&id) {
                        files.insert(file, picture);
                    }
                });
            }
        });
    }

    /// Opens a saved figure at full size in the plot's zoom window, as
    /// today's (`open_saved_plot_png`, Juanjose, 2026-11-23); a figure not read
    /// yet opens as a preview in the editor.
    pub fn open_guide_figure(&self, id: GuidedStepId, file: &str) {
        let read = self
            .guide
            .figures
            .steps
            .with_untracked(|s| s.get(&id).and_then(|f| f.get(file)).cloned());
        if let Some(Thumbnail::Ready(url, mtime)) = read {
            let base64 = url
                .strip_prefix("data:image/png;base64,")
                .unwrap_or(&url)
                .to_string();
            // A figure with options knows its step and request, so its Save
            // draws it again (`docs/design/figure-options-plan.md`, phase 4).
            if let Some(guide) = self.guide_figure(id, file, &base64) {
                self.plot_window
                    .open_guide_png(self, file, base64, mtime, guide);
            } else {
                self.plot_window.open_saved_png(self, file, base64, mtime);
            }
            return;
        }
        if self
            .project_path()
            .is_some_and(|project| figure_path(&project, file).is_some())
        {
            self.open_file(file.to_string());
        }
    }
}

impl Workbench {
    /// A Guide figure with options, as the plot window's Save draws it.
    fn guide_figure(
        &self,
        id: GuidedStepId,
        file: &str,
        base64: &str,
    ) -> Option<crate::plot_window::GuideFigure> {
        // Every figure of the Bulk Guides (Juanjose, 2026-12-07, Q874).
        self.with_quick_untracked(|q| {
            let analysis = q.analysis.as_ref()?;
            if !crate::quick::guided::slides_report(analysis) {
                return None;
            }
            let step = crate::quick::guided::step(analysis, id)?;
            let shown = step.figures.iter().find(|f| f.file == file)?;
            let name = id.label_in(analysis.kind);
            let title = format!("{} · {name}", shown.label);
            let options =
                crate::quick::guided::figure_options::figure_has_options(analysis, id, file)
                    .is_some();
            let reran = matches!(id, GuidedStepId::NearbyGenes | GuidedStepId::Motifs);
            let note = if options {
                format!("Drawn again by {name} with this figure's options.")
            } else if reran {
                let wait = if id == GuidedStepId::Motifs {
                    "minutes"
                } else {
                    "seconds"
                };
                format!("Drawn again by {name}, which runs its analysis again ({wait}).")
            } else {
                format!("Drawn again by {name} from what it measured.")
            };
            // RNA-seq's Read quality and the countings compared are drawn
            // at 150 dpi; the rest at 200.
            let atac = analysis.kind.peaks();
            let dpi = if options || reran || atac {
                200.0
            } else {
                150.0
            };
            let head = base64::engine::general_purpose::STANDARD
                .decode(base64.get(..64)?)
                .ok()?;
            let (w, h) = png_size(&head)?;
            Some(crate::plot_window::GuideFigure {
                step: id,
                title,
                file: file.to_string(),
                note,
                size: (f64::from(w) / dpi, f64::from(h) / dpi),
                explore: None,
            })
        })
        .flatten()
    }
}

/// A figure's thumbnail: the picture fitted in a 4:3 box at most
/// [`FIGURE_MAX_WIDTH`] wide (a finished step's column fills with them),
/// "Loading…" until read, or its name when it can't be shown. A press
/// opens it. With `paper` (a figure R saved, on white), a picture shown
/// sits on [`look::figure_paper`] with [`look::figure_edge`], so it never
/// has grey or black bands beside it (Juanjose, 2026-12-14, Q1335).
pub fn thumbnail(wb: &Workbench, id: GuidedStepId, file: &str, title: &str, paper: bool) -> View {
    let p = palette();
    let shown = wb.guide.figures.get(id, file);
    let open_wb = wb.clone();
    let open_file = file.to_string();
    let on_paper = paper && matches!(shown, Some(Thumbnail::Ready(..)));
    let frame = if on_paper { paper_frame() } else { frame() };
    let frame = frame
        .tooltip(look::tip(title))
        .test_id(&format!("guide-figure-{file}"))
        .on_press(move || open_wb.open_guide_figure(id, &open_file));
    match shown {
        Some(Thumbnail::Ready(url, _)) => {
            frame.child(image(url).w_full().h_full().object_fit(ResizeMode::Contain))
        }
        Some(Thumbnail::Loading) | None => frame.child(
            text("Loading…")
                .text_size(move || px(look::small()))
                .text_color(p.muted),
        ),
        Some(Thumbnail::Unavailable) => frame.child(
            text(title.to_string())
                .text_size(move || px(look::small()))
                .text_color(p.muted)
                .px(px(look::GAP_8)),
        ),
    }
}

/// A thumbnail's box: as wide as its cell, at most [`FIGURE_MAX_WIDTH`],
/// in the figures' shape, the picture centred in it.
pub fn frame() -> View {
    let p = palette();
    view()
        .w_full()
        .max_w(px(FIGURE_MAX_WIDTH))
        .aspect_ratio(FIGURE_RATIO)
        .rounded(px(look::CONTROL_RADIUS))
        .border(px(look::HAIRLINE))
        .border_color(p.line)
        .bg(look::liquid::washed(p.panel))
        .overflow_hidden()
        .items_center()
        .justify_center()
}

/// [`frame`] for a figure saved on white: the white behind it in both
/// themes, a hairline only in Light.
pub fn paper_frame() -> View {
    frame()
        .border_color(look::figure_edge())
        .bg(look::figure_paper())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_figures_under_results_figures_are_read() {
        assert_eq!(
            figure_path("/p", "results/figures/pca.png").as_deref(),
            Some("/p/results/figures/pca.png")
        );
        assert_eq!(
            figure_path("/p", "results/figures/qc/violin.png").as_deref(),
            Some("/p/results/figures/qc/violin.png")
        );
        assert!(figure_path("/p", "results/figures/../secret.png").is_none());
        assert!(figure_path("/p", "results/tables/de.png").is_none());
        assert!(figure_path("/p", "results/figures/pca.pdf").is_none());
        assert_eq!(
            preview_path("/p", ".sandhill/figure-preview/v.png").as_deref(),
            Some("/p/.sandhill/figure-preview/v.png")
        );
        assert!(preview_path("/p", ".sandhill/figure-preview/../v.png").is_none());
        assert!(preview_path("/p", ".sandhill/analysis.json").is_none());
    }

    #[test]
    fn reads_a_pngs_size_from_its_header() {
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        png.extend_from_slice(&640u32.to_be_bytes());
        png.extend_from_slice(&480u32.to_be_bytes());
        assert_eq!(png_size(&png), Some((640, 480)));
        assert_eq!(png_size(b"GIF89a"), None);
    }
}
