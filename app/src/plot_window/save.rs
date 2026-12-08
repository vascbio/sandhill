use std::{path::Path, time::Duration};

use nsh_core::prelude::*;
use sandhill_proto::{
    Call, FigureExport, FileStat, GuidedStepId, Packages, PlotRedraw, QuickResult,
};
use serde_json::{Value, json};

use super::{Item, original};
use crate::{settings, workbench::Workbench};

const POINTS_PER_INCH: f64 = 96.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Unit {
    #[default]
    Pixels,
    Inches,
    Centimetres,
}

impl Unit {
    pub fn label(self) -> &'static str {
        match self {
            Self::Pixels => "px",
            Self::Inches => "in",
            Self::Centimetres => "cm",
        }
    }

    fn pref(self) -> &'static str {
        match self {
            Self::Pixels => "pixels",
            Self::Inches => "inches",
            Self::Centimetres => "centimetres",
        }
    }

    fn scale(self, dpi: u32) -> f64 {
        match self {
            Self::Pixels => dpi.into(),
            Self::Inches => 1.0,
            Self::Centimetres => 2.54,
        }
    }
}

#[derive(Clone, PartialEq)]
pub(super) struct Options {
    pub format: String,
    pub width: String,
    pub height: String,
    pub dpi: String,
    pub unit: Unit,
    pub follow: bool,
    pub rasterize: bool,
    pub redraw: bool,
    pub recipe: bool,
    pub folder: String,
    pub name: String,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            format: "png".into(),
            width: String::new(),
            height: String::new(),
            dpi: "300".into(),
            unit: Unit::Pixels,
            follow: true,
            rasterize: false,
            redraw: false,
            recipe: false,
            folder: String::new(),
            name: String::new(),
        }
    }
}

impl Options {
    fn dpi(&self) -> Option<u32> {
        self.dpi
            .trim()
            .parse::<u32>()
            .ok()
            .filter(|d| (36..=2_400).contains(d))
    }

    fn size(&self, room: (f32, f32)) -> Option<(f64, f64, u32)> {
        let dpi = self.dpi()?;
        let read = |text: &str| {
            text.trim()
                .parse::<f64>()
                .ok()
                .filter(|n| n.is_finite() && *n > 0.0)
                .map(|n| n / self.unit.scale(dpi))
        };
        let (w, h) = if self.follow {
            (
                f64::from(room.0.max(80.0)) / POINTS_PER_INCH,
                f64::from(room.1.max(80.0)) / POINTS_PER_INCH,
            )
        } else {
            (read(&self.width)?, read(&self.height)?)
        };
        ((0.5..=100.0).contains(&w)
            && (0.5..=100.0).contains(&h)
            && w * f64::from(dpi) <= 30_000.0
            && h * f64::from(dpi) <= 30_000.0)
            .then_some((w, h, dpi))
    }

    pub fn room_fields(&self, room: (f32, f32)) -> (String, String) {
        let scale = self.unit.scale(self.dpi().unwrap_or(300));
        let n = |p: f32| dimension(f64::from(p) / POINTS_PER_INCH * scale, self.unit);
        (n(room.0), n(room.1))
    }

    pub fn change_unit(&mut self, next: Unit) {
        let dpi = self.dpi().unwrap_or(300);
        let factor = next.scale(dpi) / self.unit.scale(dpi);
        let convert = |text: &str| {
            text.trim()
                .parse::<f64>()
                .ok()
                .map(|n| dimension(n * factor, next))
                .unwrap_or_else(|| text.to_string())
        };
        self.width = convert(&self.width);
        self.height = convert(&self.height);
        self.unit = next;
    }
}

fn dimension(value: f64, unit: Unit) -> String {
    if unit == Unit::Pixels {
        format!("{value:.0}")
    } else {
        format!("{value:.2}")
    }
}

/// A Guide figure in the plot window (`docs/design/figure-options-plan.md`,
/// phase 4): its Save draws it again with its step's code and options in
/// the project's R, at the size, resolution and format picked.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct GuideFigure {
    pub step: GuidedStepId,
    /// The window's title: the figure's name and its step's, "Signal at
    /// KLK3 · Find changed regions".
    pub title: String,
    /// The figure's file in its step, as the record has it.
    pub file: String,
    /// How it is drawn again: "Drawn again by Find changed genes with
    /// this figure's options."
    pub note: String,
    /// The step's picture, in inches at the resolution it was drawn at.
    pub size: (f64, f64),
}

#[derive(Clone)]
pub(super) struct Save {
    pub item: Signal<Option<Item>>,
    /// Set when the picture is a Guide figure's.
    pub guide: Signal<Option<GuideFigure>>,
    pub position: Signal<(f32, f32, f32, f32)>,
    pub drag_origin: Signal<(f32, f32, f32, f32)>,
    pub room: Signal<(f32, f32)>,
    pub settings: Signal<bool>,
    pub options: Signal<Options>,
    pub can: Signal<Option<PlotRedraw>>,
    pub preview: Signal<Option<String>>,
    pub note: Signal<Option<String>>,
    pub working: Signal<bool>,
    pub replace: Signal<Option<(String, i64)>>,
    operation: Signal<u64>,
    revision: Signal<u64>,
}

impl Default for Save {
    fn default() -> Self {
        Self {
            item: signal(Default::default()),
            guide: signal(Default::default()),
            position: signal(Default::default()),
            drag_origin: signal(Default::default()),
            room: signal(Default::default()),
            settings: signal(Default::default()),
            options: signal(Default::default()),
            can: signal(Default::default()),
            preview: signal(Default::default()),
            note: signal(Default::default()),
            working: signal(Default::default()),
            replace: signal(Default::default()),
            operation: signal(Default::default()),
            revision: signal(Default::default()),
        }
    }
}

impl Save {
    pub fn start(&self, wb: &Workbench, item: &Item) {
        let Some(daemon) = wb.daemon() else {
            return;
        };
        self.operation.update(|n| *n += 1);
        self.revision.update(|n| *n += 1);
        let old = self.item.get_untracked();
        let project = wb.project_path().unwrap_or_default();
        let saved = settings::side_preference("plotSizing")[&wb.host][&project].clone();
        let mut opt = self.options.get_untracked();
        if old.is_none() || self.position.get_untracked().2 == 0.0 {
            let (width, height) = wb.layout.window.get_untracked();
            let (w, h) = (
                (width - 40.0).clamp(420.0, 920.0),
                (height - 54.0).clamp(350.0, 665.0),
            );
            self.position
                .set(((width - w) / 2.0, (height - h) / 2.0, w, h));
            self.settings.set(
                settings::side_preference("plotSettingsShown")
                    .as_bool()
                    .unwrap_or(true),
            );
            self.room.set((w - 260.0, h - 70.0));
            opt.unit = match saved["unit"].as_str() {
                Some("px") | Some("pixels") => Unit::Pixels,
                Some("cm") | Some("centimetres") => Unit::Centimetres,
                _ => Unit::Inches,
            };
            opt.dpi = saved["exportDpi"]
                .as_u64()
                .or_else(|| saved["dpi"].as_u64())
                .unwrap_or(300)
                .to_string();
            opt.rasterize = saved["rasterize"].as_bool().unwrap_or(false);
            opt.recipe = settings::side_preference("plotRecipe")
                .as_bool()
                .unwrap_or(false);
            opt.folder = settings::side_preference("plotFolder")[&wb.host][&project]
                .as_str()
                .unwrap_or(&project)
                .to_string();
            opt.follow = saved["exportFollow"]
                .as_bool()
                .unwrap_or(saved["mode"] != "fixed");
            let (w, h) = opt.room_fields(self.room.get_untracked());
            opt.width = saved["widthIn"]
                .as_f64()
                .or_else(|| saved["width"].as_f64())
                .map_or(w, |n| {
                    dimension(n * opt.unit.scale(opt.dpi().unwrap_or(300)), opt.unit)
                });
            opt.height = saved["heightIn"]
                .as_f64()
                .or_else(|| saved["height"].as_f64())
                .map_or(h, |n| {
                    dimension(n * opt.unit.scale(opt.dpi().unwrap_or(300)), opt.unit)
                });
        }
        opt.format = item.original_format().into();
        opt.name = item.filename();
        batch(|| {
            self.item.set(Some(item.clone()));
            self.guide.set(None);
            self.options.set(opt);
            self.preview.set(None);
            self.can.set(None);
            self.note.set(None);
            self.working.set(false);
            self.replace.set(None);
        });
        let mine = self.operation.get_untracked();
        // A picture with no session (a saved figure, a plot kept in its
        // document) can't be drawn again: saved as drawn
        // (`PlotWindow::open_drawn` says why).
        if item.session.is_empty() {
            self.can.set(Some(PlotRedraw {
                can: false,
                reason: Some("it has no session to draw it again".into()),
                png: None,
            }));
            return;
        }
        let view = self.clone();
        let wb = wb.clone();
        let ask = daemon.call_in_order::<PlotRedraw>(redraw(
            item,
            None,
            "png",
            (1.0, 1.0, 96),
            false,
            false,
        ));
        wb.clone().task(async move {
            let result = ask.await;
            if view.operation.get_untracked() != mine {
                return;
            }
            let reply = result.unwrap_or_else(|e| PlotRedraw {
                can: false,
                reason: Some(format!("{e:#}")),
                png: None,
            });
            view.can.set(Some(reply));
            view.preview(&wb);
        });
    }

    pub fn close(&self) {
        self.operation.update(|n| *n += 1);
        self.revision.update(|n| *n += 1);
        self.item.set(None);
    }

    pub fn update(&self, wb: &Workbench, f: impl FnOnce(&mut Options), preview: bool) {
        self.options.update(f);
        self.replace.set(None);
        if preview {
            self.preview(wb);
        }
    }

    /// The picture shown is a Guide figure's: Save draws it again at any
    /// size and format, from the step's picture's 8 by 6 inches at 300 dpi.
    pub fn guide(&self, guide: GuideFigure) {
        let (width, height) = guide.size;
        self.options.update(|o| {
            o.format = "png".into();
            o.follow = false;
            o.redraw = false;
            o.recipe = false;
            o.unit = Unit::Inches;
            o.dpi = "300".into();
            o.width = dimension(width, Unit::Inches);
            o.height = dimension(height, Unit::Inches);
        });
        self.can.set(Some(PlotRedraw {
            can: true,
            reason: None,
            png: None,
        }));
        self.guide.set(Some(guide));
    }

    pub fn preview(&self, wb: &Workbench) {
        self.revision.update(|n| *n += 1);
        self.preview.set(None);
        if self.guide.with_untracked(Option::is_some) {
            // The step's picture is the preview.
            return;
        }
        let (Some(daemon), Some(item)) = (wb.daemon(), self.item.get_untracked()) else {
            return;
        };
        let opt = self.options.get_untracked();
        if !opt.redraw
            || !self
                .can
                .with_untracked(|can| can.as_ref().is_some_and(|p| p.can))
        {
            return;
        }
        let Some((w, h, _)) = opt.size(self.room.get_untracked()) else {
            return;
        };
        let dpi = (1200.0 / w.max(h)).clamp(36.0, 144.0) as u32;
        let view = self.clone();
        let generation = self.revision.get_untracked();
        wb.task(async move {
            crate::daemon::runtime()
                .spawn(async { tokio::time::sleep(Duration::from_millis(350)).await })
                .await
                .ok();
            if generation != view.revision.get_untracked() {
                return;
            }
            let result = daemon
                .call_in_order::<PlotRedraw>(redraw(&item, None, "png", (w, h, dpi), true, false))
                .await;
            if generation != view.revision.get_untracked() {
                return;
            }
            match result {
                Ok(result) if result.can => view.preview.set(
                    result
                        .png
                        .map(|png| crate::workbench::data_url("image/png", &png)),
                ),
                Ok(result) => view.note.set(result.reason),
                Err(e) => view
                    .note
                    .set(Some(format!("Could not redraw the preview: {e:#}"))),
            }
        });
    }

    pub fn choose_folder(&self, wb: &Workbench) {
        let view = self.clone();
        let wb = wb.clone();
        let opt = self.options.get_untracked();
        let mine = self.operation.get_untracked();
        // A server's folder comes from Sandhill's own chooser, as today's.
        if wb.host != sandhill_link::LOCAL {
            let Some(daemon) = wb.daemon() else {
                return;
            };
            let places = wb
                .project_path()
                .into_iter()
                .map(|project| crate::welcome::folder_dialog::Place {
                    label: project.rsplit('/').next().unwrap_or(&project).to_string(),
                    path: project,
                })
                .collect();
            let chooser = wb.imports.chooser;
            let done_wb = wb.clone();
            let dialog = crate::welcome::folder_dialog::FolderDialog::new(
                daemon,
                "Choose a Folder for Plots".into(),
                "Choose".into(),
                (!opt.folder.is_empty()).then(|| opt.folder.clone()),
                places,
                std::rc::Rc::new(move |picked: Option<String>| {
                    chooser.set(None);
                    if let Some(folder) = picked
                        && mine == view.operation.get_untracked()
                    {
                        view.update(&done_wb, |o| o.folder = folder, false);
                    }
                }),
            );
            chooser.set(Some(dialog));
            return;
        }
        let pick = crate::checks::pick_paths(
            nsh_core::file_dialog::OpenDialog::folders().directory(opt.folder),
        );
        wb.clone().task(async move {
            if let Ok(Some(paths)) = pick.await
                && let Some(path) = paths.first()
                && mine == view.operation.get_untracked()
            {
                view.update(&wb, |o| o.folder = path.display().to_string(), false);
            }
        });
    }

    pub fn save(&self, wb: &Workbench) {
        if self.working.get_untracked() {
            return;
        }
        let (Some(daemon), Some(item)) = (wb.daemon(), self.item.get_untracked()) else {
            return;
        };
        let options = self.options.get_untracked();
        let name = options.name.trim();
        if name.is_empty() || name == "." || name == ".." || name.contains(['/', '\0']) {
            self.note
                .set(Some("Enter a file name without slashes.".into()));
            return;
        }
        if options.folder.trim().is_empty() {
            self.note
                .set(Some("Choose a folder to save the plot.".into()));
            return;
        }
        let can = self.can.get_untracked().is_some_and(|v| v.can);
        let size = options.size(self.room.get_untracked());
        if can && size.is_none() {
            self.note.set(Some(
                "Enter a positive width, height and resolution within the supported size.".into(),
            ));
            return;
        }
        let format = if can {
            &options.format
        } else {
            item.original_format()
        };
        let name = name.strip_suffix(&format!(".{format}")).unwrap_or(name);
        let folder = options.folder.trim();
        let folder = if Path::new(folder).is_absolute() {
            folder.to_string()
        } else {
            wb.join(folder).unwrap_or_else(|| folder.into())
        };
        let path = format!("{}/{name}.{format}", folder.trim_end_matches('/'));
        let format = format.to_string();
        let guide = self.guide.get_untracked().filter(|_| can);
        let session = wb
            .with_quick_untracked(|q| q.loaded_in.clone())
            .flatten()
            .unwrap_or_default();
        let options = Options {
            recipe: options.recipe && guide.is_none(),
            ..options
        };
        let confirmed = self.replace.get_untracked();
        let mut paths = vec![path.clone(), folder.clone()];
        let recipe_path = format!("{path}.recipe.md");
        if options.recipe {
            paths.push(recipe_path.clone());
        }
        let stat = daemon.call::<Vec<FileStat>>(Call::StatFiles { paths });
        let view = self.clone();
        let host = wb.host.clone();
        let language = wb.bottom.console.language_of(&item.session);
        let project = wb.project_path().unwrap_or_default();
        let mine = view.operation.get_untracked();
        view.working.set(true);
        view.note.set(None);
        wb.task(async move {
            let outcome = async {
                let states = stat.await?;
                let stamp = states.first().and_then(|f| f.mtime_ms);
                let recipe_stamp = states.get(2).and_then(|f| f.mtime_ms);
                if let Some(time) = stamp.or(recipe_stamp)
                    && confirmed.as_ref() != Some(&(path.clone(), time))
                {
                    return Ok::<_, anyhow::Error>(Outcome::Confirm(time));
                }
                if mine != view.operation.get_untracked() {
                    return Ok(Outcome::Closed);
                }
                if states.get(1).is_none_or(|f| f.mtime_ms.is_none()) {
                    daemon
                        .call::<Value>(Call::MakeDir {
                            path: folder.clone(),
                        })
                        .await?;
                }
                if let (Some(guide), Some((width, height, dpi))) = (&guide, size) {
                    anyhow::ensure!(!session.is_empty(), "R isn't ready yet.");
                    // Drawn again by its step, with its options.
                    let result = daemon
                        .call::<QuickResult>(Call::GuidedFigureExport {
                            session: session.clone(),
                            project: project.clone(),
                            step: guide.step,
                            figure: guide.file.clone(),
                            export: FigureExport {
                                file: path.clone(),
                                format: format.clone(),
                                width,
                                height,
                                dpi,
                            },
                        })
                        .await?;
                    if result.figures.is_empty() {
                        anyhow::bail!(
                            "{}",
                            result
                                .sentence
                                .or(result.problem.map(|p| p.message))
                                .unwrap_or_else(|| "R drew nothing.".into())
                        );
                    }
                } else if let Some(size) = size.filter(|_| can) {
                    let result = daemon
                        .call_in_order::<PlotRedraw>(redraw(
                            &item,
                            Some(path.clone()),
                            &format,
                            size,
                            false,
                            options.rasterize,
                        ))
                        .await?;
                    anyhow::ensure!(
                        result.can,
                        "{}",
                        result
                            .reason
                            .as_deref()
                            .unwrap_or("The kernel could not redraw the plot")
                    );
                } else {
                    let text = original(&daemon, &item).await?;
                    daemon
                        .call::<Value>(Call::WriteFile {
                            path: path.clone(),
                            text,
                            base64: item.mime != "image/svg+xml",
                            expected_mtime_ms: stamp,
                            create: stamp.is_none(),
                        })
                        .await?;
                }
                if options.recipe {
                    let listed = daemon.call_in_order::<Packages>(Call::ListPackages {
                        session: item.session.clone(),
                    });
                    let elapsed = timer(Duration::from_millis(2400));
                    let packages = std::future::poll_fn({
                        let mut read = Box::pin(listed);
                        let mut elapsed = Box::pin(elapsed);
                        move |cx| match read.as_mut().poll(cx) {
                            std::task::Poll::Ready(result) => std::task::Poll::Ready(result.ok()),
                            std::task::Poll::Pending if elapsed.as_mut().poll(cx).is_ready() => {
                                std::task::Poll::Ready(None)
                            }
                            std::task::Poll::Pending => std::task::Poll::Pending,
                        }
                    })
                    .await;
                    let text = recipe(&item, &path, &host, language.as_deref(), packages.as_ref());
                    if let Err(e) = daemon
                        .call::<Value>(Call::WriteFile {
                            path: recipe_path,
                            text,
                            base64: false,
                            expected_mtime_ms: recipe_stamp,
                            create: recipe_stamp.is_none(),
                        })
                        .await
                    {
                        return Ok(Outcome::RecipeFailed(format!("{e:#}")));
                    }
                }
                Ok(Outcome::Saved)
            }
            .await;
            if mine != view.operation.get_untracked() {
                return;
            }
            view.working.set(false);
            match outcome {
                Ok(Outcome::Confirm(time)) => {
                    view.replace.set(Some((path.clone(), time)));
                    view.note.set(Some(format!(
                        "{} is already there.",
                        Path::new(&path)
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                    )));
                }
                Ok(result @ (Outcome::Saved | Outcome::RecipeFailed(_))) => {
                    view.replace.set(None);
                    let message = match result {
                        Outcome::RecipeFailed(e) => {
                            format!("Saved {path}. Could not save the recipe: {e}")
                        }
                        _ => format!("Saved {path}"),
                    };
                    view.note.set(Some(message));
                    persist(&options, &host, &project, &folder, size);
                }
                Ok(Outcome::Closed) => {}
                Err(e) => {
                    view.replace.set(None);
                    view.note
                        .set(Some(format!("Could not save the plot: {e:#}")));
                }
            }
        });
    }
}

enum Outcome {
    Confirm(i64),
    Closed,
    Saved,
    RecipeFailed(String),
}

fn redraw(
    item: &Item,
    file: Option<String>,
    format: &str,
    size: (f64, f64, u32),
    show: bool,
    rasterize: bool,
) -> Call {
    Call::RedrawPlot {
        session: item.session.clone(),
        run: item.plot.run.clone(),
        image: item.image[sandhill_proto::BLOB_KEY]
            .as_str()
            .map(str::to_string),
        index: item.index,
        file,
        format: format.into(),
        width: size.0,
        height: size.1,
        dpi: size.2,
        show,
        rasterize,
    }
}

fn persist(opt: &Options, host: &str, project: &str, folder: &str, size: Option<(f64, f64, u32)>) {
    let mut folders = settings::side_preference("plotFolder");
    if !folders.is_object() {
        folders = json!({});
    }
    folders[host][project] = json!(folder);
    settings::save_side_preference("plotFolder", folders);
    if let Some((width, height, dpi)) = size {
        let mut sizes = settings::side_preference("plotSizing");
        if !sizes.is_object() {
            sizes = json!({});
        }
        let mut entry = sizes[host][project]
            .as_object()
            .cloned()
            .unwrap_or_default();
        entry.extend(
            json!({"unit":opt.unit.pref(), "exportDpi":dpi, "rasterize":opt.rasterize,
            "exportFollow":opt.follow, "widthIn":width, "heightIn":height})
            .as_object()
            .unwrap()
            .clone(),
        );
        sizes[host][project] = Value::Object(entry);
        settings::save_side_preference("plotSizing", sizes);
    }
}

fn recipe(
    item: &Item,
    path: &str,
    host: &str,
    language: Option<&str>,
    packages: Option<&Packages>,
) -> String {
    use std::fmt::Write as _;
    let source = item
        .plot
        .cell
        .as_ref()
        .map(|c| c.file.as_str())
        .unwrap_or("Console");
    let mut fence = "```".to_string();
    while item.plot.code.contains(&fence) {
        fence.push('`');
    }
    let language = language
        .filter(|s| s.eq_ignore_ascii_case("r") || s.starts_with("python"))
        .unwrap_or_default();
    let mut recipe = format!(
        "# Plot recipe

Figure: `{}`

Source: {source}

Device: {host}

Run: {}

{fence}{language}
{}
{fence}
",
        Path::new(path)
            .file_name()
            .unwrap_or_default()
            .to_string_lossy(),
        item.plot.run,
        item.plot.code,
    );
    recipe.push_str(
        "
## Packages

",
    );
    if let Some(packages) = packages {
        for package in packages.packages.iter().filter(|p| p.loaded || p.attached) {
            let _ = writeln!(recipe, "- {} {}", package.name, package.version);
        }
    } else {
        recipe.push_str(
            "Package versions were unavailable.
",
        );
    }
    recipe
}
