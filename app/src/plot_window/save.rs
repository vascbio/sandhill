use std::{path::Path, time::Duration};

use nsh_core::prelude::*;
use sandhill_proto::{
    Call, FigureExport, FileStat, GuidedStepId, Packages, PlotRedraw, QuickRequest, QuickResult,
};
use serde_json::{Value, json};

use super::{Item, original};
use crate::{settings, workbench::Workbench};

const POINTS_PER_INCH: f64 = 96.0;
const MILLIMETRES_PER_INCH: f64 = 25.4;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Unit {
    #[default]
    Pixels,
    Inches,
    Centimetres,
    Millimetres,
}

impl Unit {
    pub const ALL: [Self; 4] = [
        Self::Pixels,
        Self::Inches,
        Self::Centimetres,
        Self::Millimetres,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Pixels => "px",
            Self::Inches => "in",
            Self::Centimetres => "cm",
            Self::Millimetres => "mm",
        }
    }

    fn pref(self) -> &'static str {
        match self {
            Self::Pixels => "pixels",
            Self::Inches => "inches",
            Self::Centimetres => "centimetres",
            Self::Millimetres => "millimetres",
        }
    }

    fn scale(self, dpi: u32) -> f64 {
        match self {
            Self::Pixels => dpi.into(),
            Self::Inches => 1.0,
            Self::Centimetres => 2.54,
            Self::Millimetres => MILLIMETRES_PER_INCH,
        }
    }
}

/// A journal's widths (Q1076): Nature's one, one and a half and two
/// columns. Typed is none of them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Column {
    One,
    OneAndAHalf,
    Two,
}

impl Column {
    pub const ALL: [Self; 3] = [Self::One, Self::OneAndAHalf, Self::Two];

    pub fn label(self) -> &'static str {
        match self {
            Self::One => "One column",
            Self::OneAndAHalf => "One and a half columns",
            Self::Two => "Two columns",
        }
    }

    pub fn millimetres(self) -> f64 {
        match self {
            Self::One => 89.0,
            Self::OneAndAHalf => 120.0,
            Self::Two => 183.0,
        }
    }

    fn inches(self) -> f64 {
        self.millimetres() / MILLIMETRES_PER_INCH
    }
}

/// The resolution a format starts at (Q1104): a TIFF at 600 dots per inch,
/// a PNG at 300. PDF and SVG have none of their own.
fn default_dpi(format: &str) -> Option<u32> {
    match format {
        "png" => Some(300),
        "tiff" => Some(600),
        _ => None,
    }
}

#[derive(Clone, PartialEq)]
pub(super) struct Options {
    pub format: String,
    pub width: String,
    pub height: String,
    /// The height was typed: an Explore figure is drawn at it, whatever its
    /// measures need.
    pub height_typed: bool,
    pub dpi: String,
    /// The resolution was typed: a format no longer changes it.
    pub dpi_typed: bool,
    pub unit: Unit,
    /// The width is a journal's column, whatever the unit and resolution;
    /// `None`: typed.
    pub column: Option<Column>,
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
            height_typed: false,
            dpi: "300".into(),
            dpi_typed: false,
            unit: Unit::Pixels,
            column: None,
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
            let width = match self.column {
                Some(column) => column.inches(),
                None => read(&self.width)?,
            };
            (width, read(&self.height)?)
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

    /// The width as its field shows it: a column's in the unit at the
    /// resolution, else as typed.
    pub fn width_field(&self) -> String {
        match self.column {
            Some(column) => dimension(
                column.inches() * self.unit.scale(self.dpi().unwrap_or(300)),
                self.unit,
            ),
            None => self.width.clone(),
        }
    }

    /// Picks a journal's column, or with `None` the width typed, starting
    /// from the one shown. The height stays as typed; a size that followed
    /// the window keeps the window's height and no longer follows it.
    pub fn pick_column(&mut self, column: Option<Column>, room: (f32, f32)) {
        if self.follow {
            (self.width, self.height) = self.room_fields(room);
            self.follow = false;
        }
        self.width = self.width_field();
        self.column = column;
        self.width = self.width_field();
    }

    /// Picks `format`. The resolution moves to the format's own (Q1104)
    /// while it holds another format's, never once typed.
    pub fn change_format(&mut self, format: &str) {
        self.format = format.to_string();
        let a_default = self.dpi.trim().parse::<u32>().is_ok_and(|held| {
            ["png", "tiff"]
                .into_iter()
                .any(|f| default_dpi(f) == Some(held))
        });
        if !self.dpi_typed
            && a_default
            && let Some(own) = default_dpi(format)
        {
            self.dpi = own.to_string();
        }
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
        self.width = self.width_field();
    }
}

fn dimension(value: f64, unit: Unit) -> String {
    match unit {
        Unit::Pixels => format!("{value:.0}"),
        // Tenths of a millimetre, "89" rather than "89.0".
        Unit::Millimetres => {
            let tenths = format!("{value:.1}");
            tenths
                .strip_suffix(".0")
                .map_or_else(|| tenths.clone(), str::to_string)
        }
        _ => format!("{value:.2}"),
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
    /// Explore's Compare Groups figure: drawn again by this request
    /// (`Call::QuickFigureExport`) rather than by a Guide's step.
    pub explore: Option<Box<sandhill_proto::QuickRequest>>,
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
                Some("mm") | Some("millimetres") => Unit::Millimetres,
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
        // The last save's resolution, unless it was another format's own.
        opt.change_format(item.original_format());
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
            o.dpi_typed = false;
            o.column = None;
            o.width = dimension(width, Unit::Inches);
            o.height = dimension(height, Unit::Inches);
            o.height_typed = false;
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
        let pick =
            crate::checks::pick_paths(crate::checks::OpenDialog::folders().directory(opt.folder));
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
        let stat = daemon.call::<Vec<FileStat>>(Call::StatFiles {
            paths,
            pixels: false,
        });
        let view = self.clone();
        let host = wb.host.clone();
        let language = wb.bottom.console.language_of(&item.session);
        let project = wb.project_path().unwrap_or_default();
        let mine = view.operation.get_untracked();
        view.working.set(true);
        view.note.set(None);
        wb.task(async move {
            let outcome = async {
                let mut said = None;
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
                    let own = own_height(&options, guide);
                    let export = FigureExport {
                        file: path.clone(),
                        format: format.clone(),
                        width,
                        height: own.unwrap_or(height),
                        grows: own.is_some(),
                        dpi,
                    };
                    // Explore's Compare Groups figure is drawn again by its
                    // request; a Guide's by its step, with its options.
                    let call = match &guide.explore {
                        Some(request) => Call::QuickFigureExport {
                            session: session.clone(),
                            project: project.clone(),
                            request: request.as_ref().clone(),
                            export,
                        },
                        None => Call::GuidedFigureExport {
                            session: session.clone(),
                            project: project.clone(),
                            step: guide.step,
                            figure: guide.file.clone(),
                            export,
                        },
                    };
                    let result = daemon.call::<QuickResult>(call).await?;
                    if !result.figures.is_empty() {
                        said = result.sentence;
                    } else {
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
                Ok(Outcome::Saved(said))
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
                Ok(result @ (Outcome::Saved(_) | Outcome::RecipeFailed(_))) => {
                    view.replace.set(None);
                    let message = match result {
                        Outcome::RecipeFailed(e) => {
                            format!("Saved {path}. Could not save the recipe: {e}")
                        }
                        // How it was drawn, where that isn't as it was shown.
                        Outcome::Saved(Some(said)) => format!("Saved {path}. {said}"),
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

/// The height, in inches, that Explore's figure asks for until one is typed:
/// it grows where its measures need two rows.
fn own_height(options: &Options, guide: &GuideFigure) -> Option<f64> {
    match guide.explore.as_deref()? {
        QuickRequest::CompareGroups { spec, .. } if !options.height_typed => {
            Some(spec.figure.as_ref()?.height)
        }
        _ => None,
    }
}

enum Outcome {
    Confirm(i64),
    Closed,
    Saved(Option<String>),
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

#[cfg(test)]
mod tests {
    use super::*;

    const ROOM: (f32, f32) = (480.0, 360.0);

    /// A typed size: `width` by `height` in `unit`, at `dpi`.
    fn typed(unit: Unit, width: &str, height: &str, dpi: &str) -> Options {
        Options {
            width: width.into(),
            height: height.into(),
            dpi: dpi.into(),
            unit,
            follow: false,
            ..Options::default()
        }
    }

    #[test]
    fn each_format_starts_at_its_own_resolution() {
        // Q1104: TIFF at 600, PNG at 300; PDF and SVG keep the one there.
        let mut o = Options::default();
        assert_eq!((o.format.as_str(), o.dpi.as_str()), ("png", "300"));
        o.change_format("tiff");
        assert_eq!(o.dpi, "600");
        o.change_format("pdf");
        assert_eq!(o.dpi, "600");
        o.change_format("png");
        assert_eq!(o.dpi, "300");
        o.change_format("svg");
        assert_eq!(o.dpi, "300");
        o.change_format("tiff");
        assert_eq!((o.format.as_str(), o.dpi.as_str()), ("tiff", "600"));
        // The last save's 600 for a TIFF, restored for a PNG.
        let mut o = Options {
            dpi: "600".into(),
            ..Options::default()
        };
        o.change_format("png");
        assert_eq!(o.dpi, "300");
    }

    /// Explore's figure keeps its own height, which may grow, until one is
    /// typed; a figure page and a Guide's figure have the one shown.
    #[test]
    fn explores_figure_has_its_own_height_until_one_is_typed() {
        let spec: sandhill_proto::CompareSpec = serde_json::from_value(json!({
            "table": "t.tsv", "groups": ["A", "B"], "row_names": false,
            "one_row_is": "experiment", "compare": "control", "compare_as": "ratios",
            "measures": ["TNF", "IL-6"],
            "figure": {"file": "f.png", "format": "png", "width": 5.8, "height": 4.0, "dpi": 200},
        }))
        .unwrap();
        let page = sandhill_proto::FigurePageSpec {
            width_mm: 183.0,
            columns: 2,
            text_pt: 7.0,
            letters: Default::default(),
            panels: Vec::new(),
            figure: spec.figure.clone(),
            sandhill: None,
        };
        let compare = QuickRequest::CompareGroups {
            spec: Box::new(spec),
            live: false,
            record: false,
        };
        let page = QuickRequest::FigurePage {
            spec: Box::new(page),
        };
        for (explore, height_typed, own) in [
            (Some(compare.clone()), false, Some(4.0)),
            (Some(compare), true, None),
            (Some(page), false, None),
            (None, false, None),
        ] {
            let guide = GuideFigure {
                step: GuidedStepId::CompareGroups,
                title: String::new(),
                file: "f.png".into(),
                note: String::new(),
                // Shown in two rows already.
                size: (5.8, 6.1),
                explore: explore.map(Box::new),
            };
            let options = Options {
                height_typed,
                ..typed(Unit::Inches, "3.5", "6.10", "300")
            };
            assert_eq!(own_height(&options, &guide), own, "{guide:?}");
        }
    }

    #[test]
    fn a_typed_resolution_is_never_changed_by_a_format() {
        // 600 typed for a PNG stays a PNG's 600 after a TIFF.
        let mut o = Options {
            dpi: "600".into(),
            dpi_typed: true,
            ..Options::default()
        };
        for format in ["tiff", "png", "svg", "png"] {
            o.change_format(format);
            assert_eq!(o.dpi, "600", "{format}");
        }
        // A resolution of no format's own, restored from the last save.
        let mut o = Options {
            dpi: "450".into(),
            ..Options::default()
        };
        o.change_format("tiff");
        assert_eq!(o.dpi, "450");
        // Half-typed text is left as it is.
        let mut o = Options {
            dpi: "3".into(),
            ..Options::default()
        };
        o.change_format("tiff");
        assert_eq!(o.dpi, "3");
    }

    #[test]
    fn a_journals_columns_in_every_unit() {
        let cases = [
            (Column::One, Unit::Pixels, "300", "1051"),
            (Column::One, Unit::Pixels, "600", "2102"),
            (Column::One, Unit::Pixels, "1200", "4205"),
            (Column::One, Unit::Inches, "300", "3.50"),
            (Column::One, Unit::Centimetres, "300", "8.90"),
            (Column::One, Unit::Millimetres, "300", "89"),
            (Column::OneAndAHalf, Unit::Pixels, "300", "1417"),
            (Column::OneAndAHalf, Unit::Inches, "600", "4.72"),
            (Column::OneAndAHalf, Unit::Millimetres, "600", "120"),
            (Column::Two, Unit::Pixels, "300", "2161"),
            (Column::Two, Unit::Centimetres, "300", "18.30"),
            (Column::Two, Unit::Millimetres, "1200", "183"),
        ];
        for (column, unit, dpi, shown) in cases {
            // 3 inches high, in the unit.
            let height = dimension(3.0 * unit.scale(dpi.parse().unwrap()), unit);
            let mut o = typed(unit, "7", &height, dpi);
            o.pick_column(Some(column), ROOM);
            assert_eq!(o.width_field(), shown, "{column:?} in {unit:?} at {dpi}");
            assert_eq!(o.height, height, "the height stays as typed");
            let (width, ..) = o.size(ROOM).unwrap();
            assert!(
                (width * 25.4 - column.millimetres()).abs() < 1e-9,
                "{column:?}: {width} in"
            );
        }
    }

    #[test]
    fn a_column_keeps_its_width_whatever_the_resolution_or_unit() {
        let mut o = typed(Unit::Pixels, "1200", "800", "300");
        o.pick_column(Some(Column::One), ROOM);
        assert_eq!(o.width_field(), "1051");
        // TIFF's 600: twice the pixels, the same 89 mm.
        o.change_format("tiff");
        assert_eq!(o.width_field(), "2102");
        let (width, height, dpi) = o.size(ROOM).unwrap();
        assert!((width * 25.4 - 89.0).abs() < 1e-9);
        assert_eq!((height, dpi), (800.0 / 600.0, 600));
        o.change_unit(Unit::Millimetres);
        assert_eq!((o.width_field().as_str(), o.unit.label()), ("89", "mm"));
        assert_eq!(o.height, "33.9", "800 px at 600 dpi");
        // Typed again: from the width shown, then the person's own.
        o.pick_column(None, ROOM);
        assert_eq!((o.column, o.width.as_str()), (None, "89"));
        o.width = "100".into();
        let (width, ..) = o.size(ROOM).unwrap();
        assert!((width * 25.4 - 100.0).abs() < 1e-9);
    }

    #[test]
    fn a_column_stops_the_size_following_the_window() {
        let mut o = Options {
            unit: Unit::Inches,
            ..Options::default()
        };
        assert!(o.follow);
        o.pick_column(Some(Column::Two), ROOM);
        assert!(!o.follow);
        assert_eq!(o.width_field(), "7.20");
        // The window's height, now typed.
        assert_eq!(o.height, "3.75");
        let (width, height, dpi) = o.size(ROOM).unwrap();
        assert!((width - 183.0 / 25.4).abs() < 1e-9);
        assert_eq!((height, dpi), (3.75, 300));
    }
}
