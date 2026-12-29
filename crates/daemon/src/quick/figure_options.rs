//! A Guide figure's options (`docs/design/figure-options-plan.md`): where
//! its preview and its copy at a paper's size are drawn, and Keep, which
//! moves the preview into `results/figures/` under the figure's own name.
//! The places are the daemon's, worked out from the step and the request
//! as `run::figure_target` works out the figure's own; the app names none.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};
use sandhill_proto::{FigureExport, GuidedStepId, QuickRequest, figure_options};

use super::run::{FigureTarget, figure_target};
use crate::figure_tiff::drawn_format;

/// The previews, relative to the project.
pub const PREVIEW: &str = ".sandhill/figure-preview";
/// The copies at a paper's size, before they are copied where asked.
const EXPORT: &str = ".sandhill/figure-preview/export";
const FIGURES: &str = "results/figures";

/// The previews' folder of the project (made when missing): where the
/// Guides' figures and the bench Guides' Options… draw their previews.
pub(crate) fn preview_folder(root: &Path) -> Result<PathBuf> {
    folder_in(root, PREVIEW)
}

/// A folder of the project that is a folder (made when missing), never a
/// link out of it.
fn folder_in(root: &Path, relative: &str) -> Result<PathBuf> {
    let mut at = root.to_path_buf();
    for part in relative.split('/') {
        at.push(part);
        match fs::symlink_metadata(&at) {
            Ok(info) if info.is_dir() => {}
            Ok(_) => bail!("{relative} isn't a folder of the analysis."),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                fs::create_dir(&at).with_context(|| format!("Could not create {relative}."))?;
            }
            Err(err) => return Err(err).with_context(|| format!("Could not read {relative}.")),
        }
    }
    Ok(at)
}

/// The figure `request` draws for `step`, when it has options.
fn own_target(root: &Path, step: GuidedStepId, request: &QuickRequest) -> Result<FigureTarget> {
    let QuickRequest::Plot { plot, .. } = request else {
        bail!("Only a Guide figure has options.");
    };
    ensure!(
        figure_options(*plot).is_some(),
        "This figure has no options."
    );
    let target = figure_target(root, Some(step), request)?
        .filter(|target| target.plot.is_some())
        .context("This figure has no options.")?;
    Ok(target)
}

/// The file the figure is saved as, without its folder.
fn file_name(target: &FigureTarget, extension: &str) -> String {
    let (name, _) = target.plot.as_ref().expect("a figure target");
    format!("{}-{name}.{extension}", target.prefix)
}

/// The file R draws for `target`, relative to the project: the only one a
/// preview or copy may name.
pub(crate) fn drawn_file(target: &FigureTarget) -> String {
    let extension = target
        .export
        .as_ref()
        .map_or("png", |(format, ..)| format.as_str());
    format!(
        "{}/{}",
        target.relative.as_deref().unwrap_or(PREVIEW),
        file_name(target, extension)
    )
}

/// Where a preview, or with `export` a copy at a paper's size, of
/// `request`'s figure is drawn: drawn only into its file.
pub(crate) fn target(
    folder: &Path,
    step: GuidedStepId,
    request: &QuickRequest,
    export: Option<&FigureExport>,
) -> Result<FigureTarget> {
    let root = folder.canonicalize()?;
    let mut target = own_target(&root, step, request)?;
    let relative = match export {
        Some(export) => {
            ensure!(
                matches!(export.format.as_str(), "png" | "svg" | "pdf" | "tiff"),
                "Save a figure as PNG, SVG, PDF or TIFF."
            );
            ensure!(
                (0.5..=100.0).contains(&export.width)
                    && (0.5..=100.0).contains(&export.height)
                    && (36..=2_400).contains(&export.dpi)
                    && export.width * f64::from(export.dpi) <= 30_000.0
                    && export.height * f64::from(export.dpi) <= 30_000.0,
                "Enter a positive width, height and resolution within the supported size."
            );
            // R draws a TIFF as a PNG (`crate::figure_tiff`).
            target.export = Some((
                drawn_format(&export.format).to_string(),
                export.width,
                export.height,
                export.dpi,
            ));
            EXPORT
        }
        None => PREVIEW,
    };
    let directory = folder_in(&root, relative)?;
    target.directory = directory.to_string_lossy().into_owned();
    target.relative = Some(relative.to_string());
    Ok(target)
}

/// How a copy of a Guide figure at a paper's size is drawn
/// (`docs/design/figure-options-plan.md`, phase 4; Juanjose, 2026-12-07,
/// Q874: every figure of the Bulk Guides, Read quality, Nearby genes and
/// Motifs included).
pub(crate) enum Export {
    /// By `quick.R` in the project's R: a figure's recorded request with
    /// its options, or Nearby genes' and Motifs' analysis run again with
    /// its own files written aside.
    Template {
        request: Box<QuickRequest>,
        target: FigureTarget,
        drawn: PathBuf,
    },
    /// By one of Sandhill's base-R files, run with the project's R on the
    /// measurements its step saved.
    File {
        source: &'static str,
        name: &'static str,
        args: Vec<String>,
        drawn: PathBuf,
    },
}

/// The copies' own folder, emptied of an earlier copy's files.
fn fresh_run(root: &Path) -> Result<PathBuf> {
    let run = folder_in(root, &format!("{EXPORT}/run"))?;
    for entry in fs::read_dir(&run)? {
        let entry = entry?;
        if entry.file_type()?.is_file() {
            fs::remove_file(entry.path())?;
        }
    }
    Ok(run)
}

/// How to draw the copy of the figure saved as `figure` in `step`.
pub(crate) fn export(
    folder: &Path,
    step: GuidedStepId,
    figure: &str,
    export: &FigureExport,
) -> Result<Export> {
    use super::report_bulk::{
        READ_QUALITY_R, READ_QUALITY_TABLES, file_figure, read_quality_figure,
    };
    let root = folder.canonicalize()?;
    let analysis = super::guided::read(&root)?;
    ensure!(
        matches!(
            analysis.kind,
            sandhill_proto::GuidedKind::BulkRnaseq
                | sandhill_proto::GuidedKind::BulkAtacseq
                | sandhill_proto::GuidedKind::ChipCut
                | sandhill_proto::GuidedKind::Rtqpcr
        ) && analysis.language == sandhill_proto::GuidedLanguage::R,
        "Only the Bulk and RT-qPCR Guides' figures are drawn again here."
    );
    let recorded = analysis
        .steps
        .iter()
        .find(|s| s.id == step)
        .context("The analysis has no such step.")?;
    let shown = recorded
        .figures
        .iter()
        .find(|f| f.file == figure)
        .context("The step has no such figure.")?;
    let stem = Path::new(&shown.file)
        .file_stem()
        .and_then(|s| s.to_str())
        .context("The figure has no name.")?
        .to_string();
    // A figure drawn from a table, with its options.
    if shown.plot.is_some()
        && let Some(request) = recorded
            .requests
            .iter()
            .find(|r| sandhill_proto::draws_figure(r, shown))
    {
        let target = target(&root, step, request, Some(export))?;
        let drawn = root
            .join(EXPORT)
            .join(file_name(&target, drawn_format(&export.format)));
        let request = Box::new(super::run::resolve(&root, request)?);
        return Ok(Export::Template {
            request,
            target,
            drawn,
        });
    }
    // Nearby genes and Motifs: their analysis again, its files aside.
    let analysed = recorded.requests.iter().find(|r| match r {
        QuickRequest::AtacNearby { .. } => step == GuidedStepId::NearbyGenes,
        QuickRequest::AtacMotifs { settings, .. } => {
            step == GuidedStepId::Motifs && stem.ends_with(&format!("-{}", settings.output))
        }
        _ => false,
    });
    if let Some(request) = analysed {
        let run = fresh_run(&root)?;
        let aside = run.to_string_lossy().into_owned();
        let mut request = super::run::resolve(&root, request)?;
        match &mut request {
            QuickRequest::AtacNearby { settings, .. } => settings.directory = aside,
            QuickRequest::AtacMotifs { settings, .. } => settings.directory = aside,
            _ => {}
        }
        let mut target =
            figure_target(&root, Some(step), &request)?.context("The step draws no figure.")?;
        let directory = folder_in(&root, EXPORT)?;
        target.directory = directory.to_string_lossy().into_owned();
        target.relative = Some(EXPORT.to_string());
        target.export = Some((
            drawn_format(&export.format).to_string(),
            export.width,
            export.height,
            export.dpi,
        ));
        let drawn = directory.join(format!("{stem}.{}", drawn_format(&export.format)));
        return Ok(Export::Template {
            request: Box::new(request),
            target,
            drawn,
        });
    }
    // ATAC-seq's Read quality, from the measurements it saved.
    if read_quality_figure(step, &shown.file).is_some() {
        let run = fresh_run(&root)?;
        let picture = stem.trim_start_matches("read-quality-");
        return Ok(Export::File {
            source: READ_QUALITY_R,
            name: "atac-read-quality.R",
            args: vec![
                root.join(READ_QUALITY_TABLES)
                    .to_string_lossy()
                    .into_owned(),
                run.to_string_lossy().into_owned(),
            ],
            drawn: run.join(format!("{picture}.png")),
        });
    }
    // RNA-seq's Read quality and the two countings compared.
    if let Some(drawing) = file_figure(&shown.file) {
        let run = fresh_run(&root)?;
        let mut args: Vec<String> = drawing
            .tables
            .iter()
            .map(|(_, table)| root.join(table).to_string_lossy().into_owned())
            .collect();
        let drawn = if drawing.file == "compare-counts.R" {
            // It writes the picture it is given.
            let drawn = run.join(format!("{stem}.png"));
            args.push(drawn.to_string_lossy().into_owned());
            drawn
        } else {
            args.push(run.to_string_lossy().into_owned());
            run.join(format!("{}.png", stem.trim_start_matches("pipeline-")))
        };
        return Ok(Export::File {
            source: drawing.source,
            name: drawing.file,
            args,
            drawn,
        });
    }
    bail!("Sandhill can't draw this figure again; it's saved as the step drew it.")
}

/// The copy drawn, copied to the export's file; a TIFF written from the
/// PNG R drew.
pub(crate) fn copy_drawn(drawn: &Path, export: &FigureExport) -> Result<()> {
    ensure!(
        fs::symlink_metadata(drawn).is_ok_and(|info| info.is_file()),
        "R didn't draw the figure."
    );
    let to = Path::new(&export.file);
    ensure!(to.is_absolute(), "Choose a folder to save the figure in.");
    let result = if export.format == "tiff" {
        crate::figure_tiff::convert(drawn, to, export.dpi)
    } else {
        fs::copy(drawn, to)
            .map(|_| ())
            .with_context(|| format!("Could not save {}.", to.display()))
    };
    let _ = fs::remove_file(drawn);
    result
}

/// Keep: the preview of `request`'s figure becomes the figure's own
/// picture in `results/figures/`. Returns that file, relative to the
/// project.
pub(crate) fn keep(folder: &Path, step: GuidedStepId, request: &QuickRequest) -> Result<String> {
    let root = folder.canonicalize()?;
    let target = own_target(&root, step, request)?;
    let file = file_name(&target, "png");
    let preview = root.join(PREVIEW).join(&file);
    ensure!(
        fs::symlink_metadata(&preview).is_ok_and(|info| info.is_file()),
        "The figure hasn't been drawn with these options yet."
    );
    let figures = folder_in(&root, FIGURES)?;
    fs::rename(&preview, figures.join(&file)).with_context(|| format!("Could not keep {file}."))?;
    Ok(format!("{FIGURES}/{file}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sandhill_proto::{GuidedKind, QuickComparison, QuickPlot, QuickSettings};

    fn volcano() -> QuickRequest {
        QuickRequest::Plot {
            plot: QuickPlot::Volcano,
            table: "counts_deseq2_R1881_vs_Vehicle".into(),
            settings: Box::new(QuickSettings {
                comparison: Some(QuickComparison {
                    higher: "R1881".into(),
                    lower: "Vehicle".into(),
                }),
                ..Default::default()
            }),
            output: None,
        }
    }

    fn project() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let parent = dir.path().to_string_lossy().into_owned();
        let folder =
            crate::quick::guided::create_plan(GuidedKind::BulkRnaseq, &parent, "Prostate").unwrap();
        (dir, folder)
    }

    #[test]
    fn previews_and_keep_use_the_figures_own_name() {
        let (_dir, folder) = project();
        let request = volcano();
        let target = target(&folder, GuidedStepId::Changed, &request, None).unwrap();
        assert_eq!(target.relative.as_deref(), Some(PREVIEW));
        let name = file_name(&target, "png");
        // The figure's own name, as the step saved it.
        assert!(name.starts_with("find-changed-genes-volcano-r1881-vs-vehicle"));
        // Nothing drawn yet: nothing to keep.
        assert!(keep(&folder, GuidedStepId::Changed, &request).is_err());
        fs::write(Path::new(&target.directory).join(&name), b"png").unwrap();
        let kept = keep(&folder, GuidedStepId::Changed, &request).unwrap();
        assert_eq!(kept, format!("results/figures/{name}"));
        assert_eq!(fs::read(folder.join(&kept)).unwrap(), b"png");
        assert!(!folder.join(PREVIEW).join(&name).exists());
    }

    /// The Signal's figures (genome-browser-plan, section 6): one saved
    /// from the tab is named after what it shows, so a step keeps several
    /// side by side, and the step's own picture has its own name; their
    /// previews and Keep use those names.
    #[test]
    fn the_signals_figures_are_named_after_what_they_show() {
        let dir = tempfile::tempdir().unwrap();
        let parent = dir.path().to_string_lossy().into_owned();
        let folder =
            crate::quick::guided::create_plan(GuidedKind::BulkAtacseq, &parent, "LNCaP").unwrap();
        let signal = |plot: QuickPlot, name: &str| {
            let QuickRequest::Plot {
                table, settings, ..
            } = volcano()
            else {
                unreachable!()
            };
            let mut settings = *settings;
            settings.regions = true;
            settings.signal = Some(Box::new(sandhill_proto::QuickSignal {
                name: name.into(),
                ..Default::default()
            }));
            QuickRequest::Plot {
                plot,
                table,
                settings: Box::new(settings),
                output: None,
            }
        };
        let named = |request: &QuickRequest| {
            let target = target(&folder, GuidedStepId::Changed, request, None).unwrap();
            let (name, label) = target.plot.clone().unwrap();
            (file_name(&target, "png"), name, label)
        };
        let (klk3, _, label) = named(&signal(QuickPlot::SignalView, "KLK3"));
        // The comparison as every figure of the step has it ("R1881" has a
        // capital, so its file also carries a short hash).
        assert!(
            klk3.starts_with("find-changed-regions-signal-klk3-r1881-vs-vehicle"),
            "{klk3}"
        );
        assert_eq!(label, "Signal at KLK3");
        let (place, ..) = named(&signal(
            QuickPlot::SignalView,
            "chr19:50,840,001-50,884,000",
        ));
        assert!(
            place.starts_with(
                "find-changed-regions-signal-chr19-50840001-50884000-r1881-vs-vehicle"
            ),
            "{place}"
        );
        let (top, _, label) = named(&signal(QuickPlot::SignalTop, ""));
        assert!(
            top.starts_with("find-changed-regions-signal-most-changed-r1881-vs-vehicle"),
            "{top}"
        );
        assert_eq!(label, sandhill_proto::SIGNAL_TOP_LABEL);
        // Every name is one a saved figure may have.
        for file in [klk3, place, top] {
            assert!(super::super::run::figure_file(&format!("{FIGURES}/{file}")));
        }
    }

    #[test]
    fn only_figures_with_options_and_sane_sizes() {
        let (_dir, folder) = project();
        let QuickRequest::Plot {
            table, settings, ..
        } = volcano()
        else {
            unreachable!()
        };
        let top = QuickRequest::Plot {
            plot: QuickPlot::TopGenes,
            table,
            settings,
            output: None,
        };
        assert!(target(&folder, GuidedStepId::Changed, &top, None).is_err());
        let export = FigureExport {
            file: "/elsewhere/v.jpeg".into(),
            format: "jpeg".into(),
            width: 3.5,
            height: 2.6,
            grows: false,
            dpi: 300,
        };
        assert!(target(&folder, GuidedStepId::Changed, &volcano(), Some(&export)).is_err());
        // A TIFF (Q1076): R draws a PNG at its size and resolution.
        let tiff = FigureExport {
            format: "tiff".into(),
            dpi: 600,
            ..export.clone()
        };
        let at = target(&folder, GuidedStepId::Changed, &volcano(), Some(&tiff)).unwrap();
        assert_eq!(at.export, Some(("png".into(), 3.5, 2.6, 600)));
        assert!(drawn_file(&at).ends_with(".png"), "{}", drawn_file(&at));
        let export = FigureExport {
            format: "pdf".into(),
            ..export
        };
        let at = target(&folder, GuidedStepId::Changed, &volcano(), Some(&export)).unwrap();
        assert_eq!(at.export, Some(("pdf".into(), 3.5, 2.6, 300)));
        assert_eq!(at.relative.as_deref(), Some(EXPORT));
    }

    /// Save's TIFF (Q1076): the PNG R drew is written again as a TIFF at
    /// the export's resolution, and the PNG goes.
    #[test]
    fn a_tiff_is_written_from_the_png_r_drew() {
        let dir = tempfile::tempdir().unwrap();
        let drawn = dir.path().join("t-volcano.png");
        let mut png = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut png, 4, 3);
            encoder.set_color(png::ColorType::Rgb);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(&[200; 4 * 3 * 3]).unwrap();
            writer.finish().unwrap();
        }
        fs::write(&drawn, png).unwrap();
        let file = dir.path().join("volcano.tiff");
        let export = FigureExport {
            file: file.to_string_lossy().into_owned(),
            format: "tiff".into(),
            width: 3.5,
            height: 2.6,
            grows: false,
            dpi: 600,
        };
        copy_drawn(&drawn, &export).unwrap();
        assert!(!drawn.exists(), "the drawn PNG goes");
        let mut tiff =
            tiff::decoder::Decoder::new(std::io::Cursor::new(fs::read(&file).unwrap())).unwrap();
        assert_eq!(tiff.dimensions().unwrap(), (4, 3));
        assert_eq!(
            tiff.get_tag(tiff::tags::Tag::XResolution).unwrap(),
            tiff::decoder::ifd::Value::Rational(600, 1)
        );
    }

    #[test]
    fn every_bulk_figure_has_a_way_to_be_drawn_again() {
        let (_dir, folder) = project();
        let mut analysis = crate::quick::guided::read(&folder).unwrap();
        let quality = analysis
            .steps
            .iter_mut()
            .find(|s| s.id == GuidedStepId::ReadQuality)
            .unwrap();
        quality.set_figures(
            [
                "results/figures/read-pairs-per-sample.png",
                "results/figures/pipeline-where-reads-fall.png",
            ]
            .map(|file| sandhill_proto::GuidedFigure {
                file: file.into(),
                label: "Read quality".into(),
                plot: None,
                table: None,
            })
            .to_vec(),
        );
        crate::quick::guided::save(&folder, analysis).unwrap();
        let paper = FigureExport {
            file: "/elsewhere/figure.pdf".into(),
            format: "pdf".into(),
            width: 7.0,
            height: 3.0,
            grows: false,
            dpi: 300,
        };
        let root = folder.canonicalize().unwrap();
        let run = root.join(EXPORT).join("run");
        let file = |figure: &str| match export(&folder, GuidedStepId::ReadQuality, figure, &paper)
            .unwrap()
        {
            Export::File {
                name, args, drawn, ..
            } => (name, args, drawn),
            Export::Template { .. } => panic!("{figure} is a base-R figure"),
        };
        let (name, args, drawn) = file("results/figures/read-pairs-per-sample.png");
        assert_eq!(name, "read-quality.R");
        assert_eq!(
            args,
            [
                root.join("results/reads/read_quality.tsv")
                    .to_string_lossy()
                    .into_owned(),
                run.to_string_lossy().into_owned()
            ]
        );
        assert_eq!(drawn, run.join("read-pairs-per-sample.png"));
        let (name, _, drawn) = file("results/figures/pipeline-where-reads-fall.png");
        assert_eq!(name, "pipeline-read-quality.R");
        assert_eq!(drawn, run.join("where-reads-fall.png"));
        // As a TIFF, R draws the same PNGs (Q1076).
        let tiff = FigureExport {
            format: "tiff".into(),
            dpi: 600,
            ..paper.clone()
        };
        for (figure, png) in [
            ("read-pairs-per-sample.png", "read-pairs-per-sample.png"),
            ("pipeline-where-reads-fall.png", "where-reads-fall.png"),
        ] {
            let figure = format!("results/figures/{figure}");
            match export(&folder, GuidedStepId::ReadQuality, &figure, &tiff).unwrap() {
                Export::File { drawn, .. } => assert_eq!(drawn, run.join(png)),
                Export::Template { .. } => panic!("{figure} is a base-R figure"),
            }
        }
        // A figure the step didn't save: refused.
        assert!(
            export(
                &folder,
                GuidedStepId::ReadQuality,
                "results/figures/other.png",
                &paper
            )
            .is_err()
        );
    }
}
