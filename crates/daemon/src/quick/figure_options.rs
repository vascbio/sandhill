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

/// The previews, relative to the project.
pub const PREVIEW: &str = ".sandhill/figure-preview";
/// The copies at a paper's size, before they are copied where asked.
const EXPORT: &str = ".sandhill/figure-preview/export";
const FIGURES: &str = "results/figures";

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
                matches!(export.format.as_str(), "png" | "svg" | "pdf"),
                "Save a figure as PNG, SVG or PDF."
            );
            ensure!(
                (0.5..=100.0).contains(&export.width)
                    && (0.5..=100.0).contains(&export.height)
                    && (36..=2_400).contains(&export.dpi)
                    && export.width * f64::from(export.dpi) <= 30_000.0
                    && export.height * f64::from(export.dpi) <= 30_000.0,
                "Enter a positive width, height and resolution within the supported size."
            );
            target.export = Some((
                export.format.clone(),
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

/// The copy at a paper's size R drew for `request`, copied to the
/// export's file.
pub(crate) fn copy_export(
    folder: &Path,
    step: GuidedStepId,
    request: &QuickRequest,
    export: &FigureExport,
) -> Result<()> {
    let root = folder.canonicalize()?;
    let target = own_target(&root, step, request)?;
    let drawn = root.join(EXPORT).join(file_name(&target, &export.format));
    ensure!(
        fs::symlink_metadata(&drawn).is_ok_and(|info| info.is_file()),
        "R didn't draw the figure."
    );
    let to = Path::new(&export.file);
    ensure!(to.is_absolute(), "Choose a folder to save the figure in.");
    let result = fs::copy(&drawn, to)
        .map(|_| ())
        .with_context(|| format!("Could not save {}.", to.display()));
    let _ = fs::remove_file(&drawn);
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
            file: "/elsewhere/v.pdf".into(),
            format: "tiff".into(),
            width: 3.5,
            height: 2.6,
            dpi: 300,
        };
        assert!(target(&folder, GuidedStepId::Changed, &volcano(), Some(&export)).is_err());
        let export = FigureExport {
            format: "pdf".into(),
            ..export
        };
        let at = target(&folder, GuidedStepId::Changed, &volcano(), Some(&export)).unwrap();
        assert_eq!(at.export, Some(("pdf".into(), 3.5, 2.6, 300)));
        assert_eq!(at.relative.as_deref(), Some(EXPORT));
    }
}
