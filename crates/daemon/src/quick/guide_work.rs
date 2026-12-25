//! Phase B's local Guide work. The app, which owns the Guide's forms and
//! runs, is the only place that can answer a run request.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result, ensure};
use sandhill_proto::{
    GuideAuthor, GuideNotebook, GuideNotebookInput, GuideReportFigure, GuideRunRequest,
    GuidedAnalysis, GuidedKind, GuidedLanguage, GuidedStatus, GuidedStep, GuidedStepId,
};
use serde::Deserialize;

use super::{folder, guide_ai, guided, step_result};

const FIGURES: &str = ".sandhill/further-analysis.json";

/// The first chunk's look-up of a step's latest table by its name.
const LATEST_TABLE: &str = concat!(
    "# Every run saves its tables in a new folder. The analysis's record says\n",
    "# which folder is the latest.\n",
    "guide_steps <- jsonlite::read_json(file.path(guide_root, \".sandhill/analysis.json\"))$steps\n",
    "guide_table <- function(step, name) {\n",
    "  saved <- unlist(Filter(function(x) identical(x$id, step), guide_steps)[[1]]$outputs)\n",
    "  saved <- saved[sub(\"^results/[^/]+/[^/]+/\", \"\", saved) == name]\n",
    "  if (!length(saved)) stop(\"Run the Guide step that saves \", name, \" first.\")\n",
    "  file.path(guide_root, saved[[1]])\n",
    "}\n",
);

/// Why an agent that works none of these Guides can't run a step or make
/// a notebook.
pub(crate) const NOT_YET: &str = "Guide runs and notebooks are available in the Guides for Bulk RNA-seq, Bulk ATAC-seq, ChIP-seq, CUT&RUN and CUT&Tag, single-cell RNA-seq, RT-qPCR, Western blot and Immunofluorescence, with Claude Code or Codex.";

/// Why a histone mark's analysis takes no request for Motifs (Q981). The
/// tools were listed when the conversation began, so one can still come.
const NO_MOTIFS: &str = "This analysis has no Motifs step: its antibody is against a histone mark, and motifs are looked for only with a transcription factor.";

/// Why no request saves the cluster names: they are the analyst's, as the
/// samples' groups are, and Markers leaves them to be given again.
const NO_NAMES: &str = "The analyst names the clusters and confirms every name. Suggest names with quick_suggest and cluster_names, each with at least two of its cluster's top markers; the analyst saves them in Name the clusters.";

/// Why a request that finds the markers again ends there.
const NAMES_BETWEEN: &str = "Name the clusters comes before Compare conditions, and the analyst saves the names. Ask for the steps up to Marker genes, then for the later ones once the names are saved.";

/// The analysis, when an agent can work its Guide.
pub(crate) fn works_in(project: Option<&str>) -> Option<GuidedAnalysis> {
    let analysis = guided::read(Path::new(project?)).ok()?;
    analysis.kind.agent_works().then_some(analysis)
}

pub(crate) fn available(project: Option<&str>) -> bool {
    works_in(project).is_some()
}

pub(crate) fn supported_agent(name: Option<&str>) -> bool {
    matches!(name, Some("Claude" | "Codex"))
}

pub fn validate_run(
    project: &Path,
    analysis: &GuidedAnalysis,
    run: &GuideRunRequest,
) -> Result<()> {
    let steps = analysis.agent_steps();
    let (last, before) = steps.split_last().context(NOT_YET)?;
    ensure!(
        steps.contains(&GuidedStepId::Motifs)
            || !analysis.kind.agent_steps().contains(&GuidedStepId::Motifs)
            || !std::iter::once(&run.step)
                .chain(&run.then)
                .any(|step| *step == GuidedStepId::Motifs),
        "{NO_MOTIFS}"
    );
    ensure!(
        analysis.kind != GuidedKind::SingleCell
            || !std::iter::once(&run.step)
                .chain(&run.then)
                .any(|step| *step == GuidedStepId::Names),
        "{NO_NAMES}"
    );
    let start = steps.iter().position(|step| *step == run.step);
    let Some(start) = start else {
        let named = |step: &GuidedStepId| step.label_in(analysis.kind);
        let before = before.iter().map(named).collect::<Vec<_>>().join(", ");
        anyhow::bail!(
            "Choose {before}{}{}. {}",
            if before.is_empty() { "" } else { " or " },
            named(last),
            if analysis.kind.agent_cores_step().is_some() {
                "Start on a server stays with the analyst."
            } else {
                "The analyst confirms the other steps in the Guide."
            }
        );
    };
    ensure!(
        steps[start + 1..].starts_with(&run.then),
        "List the following steps in order, without gaps."
    );
    let mut earlier = run.step;
    for next in &run.then {
        ensure!(
            analysis.follows(earlier, *next) || analysis.kind != GuidedKind::SingleCell,
            "{NAMES_BETWEEN}"
        );
        ensure!(
            analysis.follows(earlier, *next),
            "{} can't share this card: the analyst confirms the steps after {} first.",
            next.label_in(analysis.kind),
            earlier.label_in(analysis.kind)
        );
        earlier = *next;
    }
    // What the Guide's own footer would not let the analyst run. A step
    // the request runs first counts as run.
    if let Some(cores) = analysis.kind.agent_cores_step()
        && analysis.kind.peaks()
    {
        ensure!(
            analysis.reads_counts().is_some()
                && analysis.steps.iter().any(|step| step.id == cores
                    && matches!(step.status, GuidedStatus::Done | GuidedStatus::Warning)),
            "{} first: the later steps use its region counts.",
            cores.label_in(analysis.kind)
        );
    }
    if analysis.kind == GuidedKind::SingleCell {
        // Each step reads the cells the one before it saved.
        ensure!(
            analysis.earlier_ran(run.step),
            "Finish the earlier steps first."
        );
        ensure!(
            run.changes.is_empty(),
            "Single-cell's steps take no changes. Say in words what to change and where; the analyst makes it in the Guide, and a run uses the choices shown there."
        );
    }
    for (at, step) in std::iter::once(&run.step).chain(&run.then).enumerate() {
        if let Some(words) = analysis.agent_problem(*step) {
            let mut earlier = std::iter::once(&run.step).chain(&run.then).take(at);
            let first = analysis.waits_for(*step).map(|(first, _)| first);
            ensure!(earlier.any(|step| Some(*step) == first), "{words}");
        }
    }
    if !run.changes.is_empty() {
        guide_ai::checked(
            analysis,
            &folder::card(project)?,
            &guide_ai::Suggested {
                step: run.step,
                title: String::new(),
                reason: String::new(),
                changes: run.changes.clone(),
            },
        )?;
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewNotebook {
    pub name: String,
    pub files: Vec<String>,
}

fn notebook_key(file: &str) -> Result<&str> {
    let slug = file
        .strip_prefix("notebooks/")
        .and_then(|name| {
            name.strip_suffix(".qmd")
                .or_else(|| name.strip_suffix(".ipynb"))
        })
        .context("Choose a Guide notebook.")?;
    ensure!(
        !slug.is_empty()
            && slug.len() <= 64
            && slug
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'),
        "Use a notebook name made of letters, numbers, dashes or underscores."
    );
    Ok(slug)
}

fn record(project: &Path, file: &str) -> Result<std::path::PathBuf> {
    Ok(project
        .join(".sandhill")
        .join(format!("notebook-{}.json", notebook_key(file)?)))
}

pub fn notebook(project: &Path, file: &str) -> Result<Option<GuideNotebook>> {
    let Ok(path) = record(project, file) else {
        return Ok(None);
    };
    match fs::read(path) {
        // Another kind of notebook beside it may have the same name.
        Ok(value) => {
            let notebook: GuideNotebook = serde_json::from_slice(&value)?;
            Ok((notebook.file == file).then_some(notebook))
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err.into()),
    }
}

/// Where a notebook's table is now, when its step has it: the same file,
/// or, in a Guide whose runs each save into a folder of their own, the
/// latest run's under the same name.
fn current_file<'a>(
    analysis: &'a GuidedAnalysis,
    input: &'a GuideNotebookInput,
) -> Option<(&'a GuidedStep, &'a str)> {
    let step = analysis.steps.iter().find(|step| {
        step.id == input.step && matches!(step.status, GuidedStatus::Done | GuidedStatus::Warning)
    })?;
    let file = step.outputs.iter().find(|file| match &input.name {
        Some(name) => table_name(file) == Some(name.as_str()),
        None => **file == input.file,
    })?;
    Some((step, file))
}

/// A table's name inside its run's folder:
/// `results/tables/image-groups-x7/prism/share.csv` is `prism/share.csv`.
fn table_name(file: &str) -> Option<&str> {
    let (_, rest) = file.strip_prefix("results/")?.split_once('/')?;
    let (_, name) = rest.split_once('/')?;
    Some(name)
}

/// When the step last ran, by its History.
fn ran_at(step: &GuidedStep) -> Option<i64> {
    step.history
        .iter()
        .rev()
        .find(|entry| entry.elapsed_ms.is_some())
        .map(|entry| entry.at_ms)
}

pub fn stale_inputs(project: &Path, notebook: &GuideNotebook) -> Result<Vec<GuidedStepId>> {
    let analysis = guided::read(project)?;
    let mut stale = Vec::new();
    for input in &notebook.inputs {
        let now = current_file(&analysis, input);
        let valid = now.is_some_and(|(step, _)| ran_at(step) == input.ran_at_ms);
        let file = now.map_or(input.file.as_str(), |(_, file)| file);
        let fingerprint = folder::inside(project, file)?
            .canonicalize()
            .ok()
            .filter(|file| folder::named(project, file).is_some())
            .and_then(|file| guided::file_sha256(&file).ok());
        if (!valid || fingerprint.as_deref() != Some(&input.sha256)) && !stale.contains(&input.step)
        {
            stale.push(input.step);
        }
    }
    Ok(stale)
}

pub fn refresh_notebook(project: &Path, file: &str) -> Result<()> {
    let _lock = guided::record_lock(project)?;
    let mut notebook =
        notebook(project, file)?.context("Choose a notebook made from the Guide.")?;
    let analysis = guided::read(project)?;
    for input in &mut notebook.inputs {
        let (step, now) = current_file(&analysis, input)
            .context("Run the Guide step that supplies this table first.")?;
        let (now, ran_at_ms) = (now.to_owned(), ran_at(step));
        let source = folder::inside(project, &now)?.canonicalize()?;
        ensure!(
            folder::named(project, &source).is_some(),
            "Choose a table inside the analysis."
        );
        input.file = now;
        input.sha256 = guided::file_sha256(&source)?;
        input.ran_at_ms = ran_at_ms;
    }
    crate::files::write_atomic(
        &record(project, file)?,
        &serde_json::to_vec_pretty(&notebook)?,
    )
}

/// The code that loads a saved result in a notebook's first chunk or cell,
/// where `place` is the code for its path. Single-cell's notebooks also
/// take the saved cells themselves (B3).
fn loader(analysis: &GuidedAnalysis, file: &str, place: &str) -> Result<String> {
    let cells = analysis.kind == GuidedKind::SingleCell;
    let python = analysis.language == GuidedLanguage::Python;
    let extension = Path::new(file).extension().and_then(|name| name.to_str());
    Ok(match (extension, python) {
        (Some("csv"), false) => format!("read.csv({place}, check.names = FALSE)"),
        (Some("tsv"), false) => format!("read.delim({place}, check.names = FALSE)"),
        (Some("rds"), false) if cells => format!("readRDS({place})"),
        (Some("csv"), true) => format!("pd.read_csv({place})"),
        (Some("tsv"), true) => format!("pd.read_csv({place}, sep=\"\\t\")"),
        (Some("h5ad"), true) if cells => format!("ad.read_h5ad({place})"),
        _ if cells && python => {
            anyhow::bail!("Choose a saved CSV or TSV table, or the saved cells (.h5ad).")
        }
        _ if cells => anyhow::bail!("Choose a saved CSV or TSV table, or the saved cells (.rds)."),
        _ => anyhow::bail!("Choose a saved CSV or TSV table."),
    })
}

/// A Quarto document in an R Guide, a Jupyter notebook in a Python one
/// (B3), with `loads` in its first chunk or cell.
fn notebook_text(language: GuidedLanguage, loads: &str) -> Result<String> {
    if language != GuidedLanguage::Python {
        return Ok(format!(
            concat!(
                "## From the Guide\n\n```{{r}}\n#| label: from-the-guide\n",
                "guide_root <- if (dir.exists(\"results\")) \".\" else \"..\"\n",
                "guide_results <- list()\n{}```\n",
            ),
            loads
        ));
    }
    let cells = if loads.contains("ad.read_h5ad(") {
        "import anndata as ad\n"
    } else {
        ""
    };
    let code = format!(
        concat!(
            "from pathlib import Path\n\n{}import pandas as pd\n\n",
            "guide_root = Path(\".\") if Path(\"results\").is_dir() else Path(\"..\")\n",
            "guide_results = {{}}\n{}",
        ),
        cells,
        loads.trim_end()
    );
    crate::cells::write_notebook(&serde_json::json!({
        "cells": [
            {"cell_type": "markdown", "id": "from-the-guide-title", "metadata": {},
             "source": ["## From the Guide"]},
            {"cell_type": "code", "id": "from-the-guide", "metadata": {},
             "execution_count": null, "outputs": [],
             "source": code.split_inclusive('\n').collect::<Vec<_>>()},
        ],
        "metadata": {"language_info": {"name": "python"}},
        "nbformat": 4,
        "nbformat_minor": 5,
    }))
}

pub fn create_notebook(
    project: &Path,
    request: NewNotebook,
    author: GuideAuthor,
) -> Result<GuideNotebook> {
    use std::io::Write;

    let _lock = guided::record_lock(project)?;
    let analysis = guided::read(project)?;
    ensure!(analysis.kind.agent_works(), "{NOT_YET}");
    let python = analysis.language == GuidedLanguage::Python;
    let extension = if python { "ipynb" } else { "qmd" };
    let file = format!("notebooks/{}.{extension}", request.name.trim());
    let metadata = record(project, &file)?;
    let path = folder::inside(project, &file)?;
    ensure!(
        !path.exists(),
        "A notebook already has that name. Open it or choose another name."
    );
    ensure!(
        (1..=12).contains(&request.files.len()),
        "Choose between one and twelve saved result tables."
    );
    let mut inputs = Vec::new();
    // Each run of this Guide saves into a folder with a new name, so the
    // chunk asks the analysis's record which table is the latest.
    let named = analysis.kind == GuidedKind::Immunofluorescence;
    let mut loads = String::from(if named { LATEST_TABLE } else { "" });
    for file in request.files {
        ensure!(
            file.starts_with("results/")
                && !inputs
                    .iter()
                    .any(|input: &GuideNotebookInput| input.file == file),
            "Choose distinct tables saved under results/."
        );
        let step = analysis
            .steps
            .iter()
            .find(|step| {
                matches!(step.status, GuidedStatus::Done | GuidedStatus::Warning)
                    && step.outputs.contains(&file)
            })
            .with_context(|| format!("{file} is not a saved output from a finished step."))?;
        let name = table_name(&file).filter(|_| named).map(str::to_owned);
        ensure!(
            name.is_none()
                || !inputs
                    .iter()
                    .any(|input: &GuideNotebookInput| input.name == name),
            "Two of these tables are both named {}. Choose one of them.",
            name.as_deref().unwrap_or(&file)
        );
        let quoted = serde_json::to_string(name.as_ref().unwrap_or(&file))?;
        let place = if named {
            format!("guide_table({}, {quoted})", serde_json::to_value(step.id)?)
        } else if python {
            format!("guide_root / {quoted}")
        } else {
            format!("file.path(guide_root, {quoted})")
        };
        let load = loader(&analysis, &file, &place)?;
        let path = folder::inside(project, &file)?.canonicalize()?;
        ensure!(
            folder::named(project, &path).is_some(),
            "Choose a table inside this analysis."
        );
        let sha256 = guided::file_sha256(&path)?;
        let ran_at_ms = ran_at(step);
        let kept = if python {
            format!("guide_results[{quoted}] =")
        } else {
            format!("guide_results[[{quoted}]] <-")
        };
        loads.push_str(&format!(
            "# {} · run time {} · SHA-256 {sha256}\n{kept} {load}\n",
            step.id.label_in(analysis.kind),
            ran_at_ms.map_or_else(|| "not recorded".into(), |stamp| stamp.to_string()),
        ));
        inputs.push(GuideNotebookInput {
            step: step.id,
            file,
            name,
            sha256,
            ran_at_ms,
        });
    }
    let source = notebook_text(analysis.language, &loads)?;
    let notebook = GuideNotebook {
        file,
        author,
        inputs,
    };
    let parent = path
        .parent()
        .context("Choose a notebook inside the analysis.")?;
    fs::create_dir_all(parent)?;
    ensure!(
        parent.canonicalize()?.starts_with(project),
        "Choose a notebook inside the analysis."
    );
    let mut output = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)?;
    let saved = output
        .write_all(source.as_bytes())
        .map_err(anyhow::Error::from)
        .and_then(|()| {
            crate::files::write_atomic(&metadata, &serde_json::to_vec_pretty(&notebook)?)
        });
    if let Err(error) = saved {
        let _ = fs::remove_file(path);
        return Err(error);
    }
    Ok(notebook)
}

fn saved_figures(project: &Path) -> Result<Vec<GuideReportFigure>> {
    match fs::read(project.join(FIGURES)) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(err) => Err(err.into()),
    }
}

pub fn report_figures(project: &Path) -> Result<Vec<GuideReportFigure>> {
    let mut figures = saved_figures(project)?;
    for figure in &mut figures {
        figure.stale = stale_inputs(project, &figure.notebook)?;
    }
    Ok(figures)
}

pub fn add_figure(
    project: &Path,
    file: &str,
    caption: &str,
    code: String,
    png: &str,
) -> Result<()> {
    let _lock = guided::record_lock(project)?;
    let notebook =
        notebook(project, file)?.context("Choose a figure from a notebook made from the Guide.")?;
    let caption = caption.split_whitespace().collect::<Vec<_>>().join(" ");
    ensure!(
        !caption.is_empty() && caption.chars().count() <= 300,
        "Enter a caption of up to 300 characters."
    );
    ensure!(
        code.len() <= 100_000,
        "This figure has too much source code to include."
    );
    let bytes = sandhill_proto::decode_base64(png)?;
    ensure!(
        bytes.starts_with(b"\x89PNG\r\n\x1a\n") && bytes.len() <= 16 * 1024 * 1024,
        "This figure must be a PNG of at most 16 MB."
    );
    let parent = project.join("results/figures");
    fs::create_dir_all(&parent)?;
    ensure!(
        folder::named(project, &parent.canonicalize()?).is_some(),
        "The figures folder must be inside this analysis."
    );
    let mut figures = saved_figures(project)?;
    let filename = format!(
        "results/figures/extra-{}-{}.png",
        notebook_key(file)?,
        crate::journal::now_ms()
    );
    let path = folder::inside(project, &filename)?;
    ensure!(!path.exists(), "The figure already exists. Try again.");
    outdate_report(project)?;
    crate::files::write_atomic(&path, &bytes)?;
    figures.push(GuideReportFigure {
        file: filename,
        caption,
        notebook,
        code,
        stale: Vec::new(),
    });
    if let Err(error) = crate::files::write_atomic(
        &project.join(FIGURES),
        &serde_json::to_vec_pretty(&figures)?,
    ) {
        let _ = fs::remove_file(path);
        return Err(error);
    }
    Ok(())
}

pub fn remove_figure(project: &Path, file: &str) -> Result<()> {
    let _lock = guided::record_lock(project)?;
    let mut figures = saved_figures(project)?;
    let before = figures.len();
    figures.retain(|figure| figure.file != file);
    if figures.len() == before {
        return Ok(());
    }
    // An earlier report can still refer to the saved picture. Only its
    // inclusion in the next report changes here.
    outdate_report(project)?;
    crate::files::write_atomic(
        &project.join(FIGURES),
        &serde_json::to_vec_pretty(&figures)?,
    )
}

/// A report already written lacks the figure just added, or still has the
/// one just removed: it is out of date until it is written again, as when a
/// Guide's figure is kept with new options (Juanjose, 2026-12-22). Marked
/// here, under the record's lock, so that a figure added while a report is
/// being written counts too, and in every Guide. Only a change marks it:
/// an analysis from before opens as it was.
fn outdate_report(project: &Path) -> Result<()> {
    let mut analysis = guided::read(project)?;
    let report = analysis
        .steps
        .iter_mut()
        .find(|step| step.id == GuidedStepId::Report && step_result::stands(step));
    let Some(report) = report else {
        return Ok(());
    };
    step_result::outdate(report);
    guided::save_record(project, &analysis)
}

pub const MORE_METHODS: &str =
    "Further analyses are in notebooks/ and were prepared with an AI assistant.";

pub fn figure_caption(kind: GuidedKind, figure: &GuideReportFigure) -> String {
    if figure.stale.is_empty() {
        return figure.caption.clone();
    }
    let steps = figure
        .stale
        .iter()
        .map(|step| step.label_in(kind))
        .collect::<Vec<_>>()
        .join(", ");
    format!("{} (Made before {steps} last ran.)", figure.caption)
}

pub fn further_analysis(kind: GuidedKind, report: String, figures: &[GuideReportFigure]) -> String {
    if figures.is_empty() {
        return report;
    }
    let mut section = String::from("## Further analysis\n\n");
    for figure in figures {
        let caption = super::guided::heading(&figure_caption(kind, figure));
        section.push_str(&format!(
            "![{caption}]({})\n\nMade in `{}`, a notebook created with {}, outside the Guide’s tested steps.\n\n",
            figure.file, figure.notebook.file, figure.notebook.author.agent,
        ));
        if !figure.code.is_empty() {
            let n = figure
                .code
                .split(|ch| ch != '`')
                .map(str::len)
                .max()
                .unwrap_or(0);
            let fence = "`".repeat(3.max(n + 1));
            let language = if figure.notebook.file.ends_with(".ipynb") {
                "python"
            } else {
                "r"
            };
            section.push_str(&format!(
                "<details>\n<summary>Code</summary>\n\n{fence}{language}\n{}\n{fence}\n\n</details>\n\n",
                figure.code,
            ));
        }
    }
    if let Some((before, methods)) = report.split_once("\n## Methods\n\n") {
        format!("{before}\n{section}## Methods\n\n{MORE_METHODS}\n\n{methods}")
    } else {
        format!("{report}{section}## Methods\n\n{MORE_METHODS}\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sandhill_proto::{
        ChipChoice, ChipMethod, ChipSpikeIn, ChipTarget, GuideChanges, GuidedStep,
    };

    fn project(parent: &Path) -> std::path::PathBuf {
        let parent = parent.canonicalize().unwrap();
        let counts = parent.join("human-counts.csv");
        fs::write(&counts, "gene,one,two\nENSG00000000001,10,15\n").unwrap();
        guided::create(
            GuidedKind::BulkRnaseq,
            GuidedLanguage::R,
            parent.to_str().unwrap(),
            "Human counts",
            &[counts.to_string_lossy().into_owned()],
            None,
        )
        .unwrap()
    }

    #[test]
    fn report_uses_a_saved_notebook_picture_and_preserves_edited_reports() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path());
        let file = "results/changed.csv";
        fs::write(root.join(file), "gene,log2FoldChange\nENSG00000000001,2\n").unwrap();
        let mut analysis = guided::read(&root).unwrap();
        let step = analysis
            .steps
            .iter_mut()
            .find(|step| step.id == GuidedStepId::Changed)
            .unwrap();
        step.status = GuidedStatus::Done;
        step.outputs = vec![file.into()];
        guided::save(&root, analysis).unwrap();
        let author = GuideAuthor {
            agent: "Codex".into(),
            conversation: "test".into(),
            model: None,
        };
        let doc = create_notebook(
            &root,
            NewNotebook {
                name: "one-figure".into(),
                files: vec![file.into()],
            },
            author,
        )
        .unwrap();
        assert!(stale_inputs(&root, &doc).unwrap().is_empty());
        let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+aPgAAAABJRU5ErkJggg==";
        add_figure(
            &root,
            &doc.file,
            "One comparison",
            "stop('only shown as code')".into(),
            png,
        )
        .unwrap();
        let figures = report_figures(&root).unwrap();
        assert_eq!(figures.len(), 1);
        // A report never written has nothing to be out of date.
        let status = || {
            let analysis = guided::read(&root).unwrap();
            let report = analysis.steps.iter().find(|s| s.id == GuidedStepId::Report);
            report.unwrap().status
        };
        assert_eq!(status(), GuidedStatus::NotRun);
        let report = guided::write_report(&root).unwrap();
        assert_eq!(status(), GuidedStatus::Done);
        let written = fs::read_to_string(root.join(&report.file)).unwrap();
        assert!(written.contains("## Further analysis"));
        assert!(written.contains(&figures[0].file));
        assert!(written.contains("stop('only shown as code')"));
        assert!(!written.contains("```{r}\nstop("));
        assert!(root.join("scripts/one-figure.qmd").is_file());
        fs::write(root.join(&report.file), written + "Analyst edit.\n").unwrap();
        fs::write(root.join(file), "gene,log2FoldChange\nENSG00000000001,3\n").unwrap();
        assert_eq!(
            report_figures(&root).unwrap()[0].stale,
            vec![GuidedStepId::Changed]
        );
        assert_eq!(status(), GuidedStatus::Done, "reading marks nothing");
        remove_figure(&root, "results/figures/extra-none.png").unwrap();
        assert_eq!(status(), GuidedStatus::Done, "nothing was removed");
        remove_figure(&root, &figures[0].file).unwrap();
        assert_eq!(status(), GuidedStatus::OutOfDate);
        let next = guided::write_report(&root).unwrap();
        assert_eq!(status(), GuidedStatus::Done);
        assert_ne!(next.file, report.file);
        assert!(
            fs::read_to_string(root.join(&report.file))
                .unwrap()
                .contains("Analyst edit.")
        );
        assert!(
            !fs::read_to_string(root.join(next.file))
                .unwrap()
                .contains("One comparison")
        );
        assert!(root.join(&figures[0].file).is_file());
        // One added after the report: out of date until it is written again,
        // also when a choice that no run has used had put it out of date.
        let mut waits = guided::read(&root).unwrap();
        for step in &mut waits.steps {
            step_result::outdate_untried(step, GuidedStepId::Changed);
        }
        guided::save(&root, waits).unwrap();
        let code = "plot(1)".to_string();
        add_figure(&root, &doc.file, "Added since", code, png).unwrap();
        assert_eq!(status(), GuidedStatus::OutOfDate);
        let mut stopped = guided::read(&root).unwrap();
        step_result::restore(&mut stopped, GuidedStepId::Changed);
        guided::save(&root, stopped).unwrap();
        assert_eq!(status(), GuidedStatus::OutOfDate);
        let last = guided::write_report(&root).unwrap();
        assert_eq!(status(), GuidedStatus::Done);
        let last = fs::read_to_string(root.join(last.file)).unwrap();
        assert!(last.contains("Added since"));
    }

    fn counted(kind: GuidedKind, ran: &[GuidedStepId]) -> GuidedAnalysis {
        counted_as(kind, None, ran)
    }

    /// An analysis whose steps after the reads have `ran`, with ChIP-seq's
    /// choices in Your reads.
    fn counted_as(
        kind: GuidedKind,
        chip: Option<ChipChoice>,
        ran: &[GuidedStepId],
    ) -> GuidedAnalysis {
        let counts = "results/peaks/region_counts.tsv";
        let mut analysis: GuidedAnalysis = serde_json::from_value(serde_json::json!({
            "version": 1, "kind": kind, "name": "Open regions",
            "inputs": [{"role": "counts", "file": counts, "sha256": "", "source": counts, "bytes": 0}],
            "reads": {"selection": {"organism": "human", "samples": [], "sample_sheet": null},
                      "reference": null, "tools": [], "counts": counts,
                      "atac": chip.map(|chip| serde_json::json!({"assignments": [], "chip": chip}))},
            "steps": []
        }))
        .unwrap();
        analysis.add_missing_steps();
        for step in &mut analysis.steps {
            if ran.contains(&step.id) {
                step.status = GuidedStatus::Done;
            }
        }
        analysis
    }

    /// Every step of every Guide, once.
    fn all_steps() -> Vec<GuidedStepId> {
        let mut all: Vec<GuidedStepId> = Vec::new();
        for kind in [
            GuidedKind::BulkRnaseq,
            GuidedKind::BulkAtacseq,
            GuidedKind::ChipCut,
            GuidedKind::SingleCell,
            GuidedKind::Rtqpcr,
            GuidedKind::WesternBlot,
            GuidedKind::Immunofluorescence,
        ] {
            for step in kind.steps() {
                if !all.contains(step) {
                    all.push(*step);
                }
            }
        }
        all
    }

    fn asks(step: GuidedStepId, then: &[GuidedStepId]) -> GuideRunRequest {
        GuideRunRequest {
            step,
            changes: GuideChanges::default(),
            then: then.to_vec(),
        }
    }

    #[test]
    fn a_region_step_waits_for_the_step_it_reads() {
        use GuidedStepId::*;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let refused = |analysis: &GuidedAnalysis, step, then: &[GuidedStepId]| {
            validate_run(root, analysis, &asks(step, then))
                .unwrap_err()
                .to_string()
        };
        let fresh = counted(GuidedKind::BulkAtacseq, &[]);
        assert!(refused(&fresh, Quality, &[]).starts_with("Find the peaks first"));
        let peaks = counted(GuidedKind::BulkAtacseq, &[FindPeaks]);
        assert!(validate_run(root, &peaks, &asks(Quality, &[])).is_ok());
        assert!(refused(&peaks, Changed, &[]).starts_with("Run Nearby genes first"));
        assert_eq!(
            refused(&peaks, Motifs, &[Pathways]),
            "Find changed regions first."
        );
        // The same request runs what the next step reads.
        let whole = asks(Quality, &[NearbyGenes, Changed, Motifs, Pathways]);
        assert!(validate_run(root, &peaks, &whole).is_ok());
        assert!(refused(&peaks, NearbyGenes, &[Motifs]).contains("without gaps"));
        // The hours on the server, and the Report, are never an agent's.
        for step in [FindPeaks, ReadQuality, Samples, Report] {
            assert_eq!(
                refused(&peaks, step, &[]),
                "Choose Quality check, Nearby genes, Find changed regions, Motifs or Pathways. Start on a server stays with the analyst."
            );
        }
    }

    /// Single-cell's analysis in one of its languages, from matrices or
    /// from reads, with `ran` finished.
    fn cells(language: GuidedLanguage, reads: bool, ran: &[GuidedStepId]) -> GuidedAnalysis {
        let mut analysis: GuidedAnalysis = serde_json::from_value(serde_json::json!({
            "version": 1, "kind": "single-cell", "language": language, "name": "Cells",
            "inputs": [{"role": "cell-ranger", "file": "data/one", "sha256": "", "source": "one", "bytes": 0}],
            "reads": reads.then(|| serde_json::json!({
                "selection": {"organism": "human", "samples": [], "sample_sheet": null},
                "reference": null, "tools": []})),
            "steps": []
        }))
        .unwrap();
        analysis.steps = analysis
            .step_order()
            .iter()
            .map(|id| GuidedStep::new(*id))
            .collect();
        for step in &mut analysis.steps {
            if ran.contains(&step.id) {
                step.status = GuidedStatus::Done;
            }
        }
        analysis
    }

    #[test]
    fn a_single_cell_request_never_passes_the_names() {
        use GuidedStepId::*;
        let dir = tempfile::tempdir().unwrap();
        let said = |analysis: &GuidedAnalysis, step, then: &[GuidedStepId]| {
            validate_run(dir.path(), analysis, &asks(step, then)).map_err(|err| err.to_string())
        };
        let earlier = Err("Finish the earlier steps first.".to_string());
        for (language, whole) in [
            (GuidedLanguage::R, &[Clusters, Markers][..]),
            (GuidedLanguage::Python, &[Normalise, Clusters, Markers][..]),
        ] {
            let fresh = cells(language, false, &[]);
            assert_eq!(said(&fresh, Quality, &[]), earlier);
            let grouped = cells(language, false, &[Samples]);
            assert_eq!(said(&grouped, Quality, whole), Ok(()));
            assert_eq!(said(&grouped, Clusters, &[Markers]), earlier);
            // Names saved for the clusters there are now don't name the
            // ones the request is about to find.
            let order = grouped.step_order();
            let named = cells(language, false, &order[..order.len() - 3]);
            assert_eq!(said(&named, Compare, &[Pathways]), Ok(()));
            assert_eq!(said(&named, Pathways, &[]), earlier);
            assert_eq!(
                said(&named, Markers, &[Compare]).unwrap_err(),
                NAMES_BETWEEN
            );
            for (step, then) in [(Names, &[][..]), (Markers, &[Names, Compare][..])] {
                assert_eq!(said(&named, step, then).unwrap_err(), NO_NAMES);
            }
            assert!(
                said(&named, Quality, &[Markers])
                    .unwrap_err()
                    .contains("without gaps")
            );
            // The hours on the server and the Report stay the analyst's.
            for step in [CountReads, ReadQuality, Samples, Report] {
                let refusal = said(&cells(language, true, &[]), step, &[]).unwrap_err();
                assert!(refusal.ends_with("Start on a server stays with the analyst."));
                assert_eq!(
                    refusal.contains("Normalise"),
                    language == GuidedLanguage::Python
                );
            }
            let mut run = asks(Compare, &[]);
            run.changes.method = Some(sandhill_proto::QuickDeMethod::Edger);
            let refusal = validate_run(dir.path(), &named, &run).unwrap_err();
            assert!(refusal.to_string().contains("take no changes"));
        }
        // R has no step of its own for normalising.
        let refusal = said(&cells(GuidedLanguage::R, false, &[Samples]), Normalise, &[]);
        assert!(refusal.unwrap_err().starts_with("Choose Quality check"));
    }

    /// RT-qPCR, Western blot and Immunofluorescence run on this Mac: a
    /// refusal says so, and one card never passes over a step the analyst
    /// confirms (Juanjose, 2026-12-22).
    #[test]
    fn a_request_never_passes_over_what_the_analyst_confirms() {
        use GuidedStepId::*;
        let dir = tempfile::tempdir().unwrap();
        let said = |analysis: &GuidedAnalysis, step, then: &[GuidedStepId]| {
            validate_run(dir.path(), analysis, &asks(step, then)).map_err(|error| error.to_string())
        };
        for (kind, first, own) in [
            (GuidedKind::Rtqpcr, ReferenceGenes, Targets),
            (GuidedKind::WesternBlot, Normalise, Bands),
        ] {
            let fresh = counted(kind, &[]);
            assert!(
                said(&fresh, CompareGroups, &[])
                    .unwrap_err()
                    .contains(first.label_in(kind))
            );
            assert!(said(&counted(kind, &[first]), CompareGroups, &[]).is_ok());
            for step in [first, own, Report] {
                assert_eq!(
                    said(&counted(kind, &[first]), step, &[]).unwrap_err(),
                    "Choose Compare groups. The analyst confirms the other steps in the Guide."
                );
            }
        }
        let kind = GuidedKind::Immunofluorescence;
        let ready = counted(kind, &[Images, Channels, Samples]);
        assert!(said(&ready, ImageQuality, &[FindCells]).is_ok());
        assert_eq!(
            said(&ready, FindCells, &[]).unwrap_err(),
            "Check the images first."
        );
        assert!(
            said(&counted(kind, &[ImageQuality]), FindCells, &[CompareGroups])
                .unwrap_err()
                .contains("can't share this card")
        );
        assert!(
            said(&counted(kind, &[Images]), ImageQuality, &[])
                .unwrap_err()
                .starts_with("Confirm Your images")
        );
    }

    /// Every run of an image step saves into a folder with a new name: the
    /// notebook asks the record for the latest table, goes out of date when
    /// there is one, and is brought up to date by Run All.
    #[test]
    fn an_image_notebook_follows_its_table_to_the_new_folder() {
        use GuidedStepId::*;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        fs::create_dir_all(root.join(".sandhill")).unwrap();
        let ran = |folder: &str, value: &str, at_ms: i64| {
            let tables = [
                format!("results/tables/{folder}/samples.csv"),
                format!("results/tables/{folder}/prism/share.csv"),
            ];
            for table in &tables {
                fs::create_dir_all(root.join(table).parent().unwrap()).unwrap();
                fs::write(root.join(table), format!("sample,share\nA,{value}\n")).unwrap();
            }
            let mut analysis = counted(GuidedKind::Immunofluorescence, &[CompareGroups]);
            let step = analysis
                .steps
                .iter_mut()
                .find(|step| step.id == CompareGroups)
                .unwrap();
            step.outputs = tables.to_vec();
            step.history.push(sandhill_proto::GuideHistory {
                at_ms,
                elapsed_ms: Some(10),
                author: None,
                changes: Vec::new(),
                made_from: None,
                stopped_ms: None,
                unsaved: None,
                applied: None,
            });
            fs::write(
                root.join(sandhill_proto::GUIDED_RECORD),
                serde_json::to_vec(&analysis).unwrap(),
            )
            .unwrap();
            tables
        };
        let tables = ran("image-groups-one", "0.2", 1);
        let author = GuideAuthor {
            agent: "Codex".into(),
            conversation: "test".into(),
            model: None,
        };
        let made = create_notebook(
            &root,
            NewNotebook {
                name: "shares".into(),
                files: tables.to_vec(),
            },
            author.clone(),
        )
        .unwrap();
        let source = fs::read_to_string(root.join(&made.file)).unwrap();
        for line in [
            "guide_results[[\"samples.csv\"]] <- read.csv(guide_table(\"compare-groups\", \"samples.csv\")",
            "guide_results[[\"prism/share.csv\"]] <- read.csv(guide_table(\"compare-groups\", \"prism/share.csv\")",
        ] {
            assert!(source.contains(line), "{source}");
        }
        assert!(!source.contains("image-groups-one"), "{source}");
        assert!(stale_inputs(&root, &made).unwrap().is_empty());
        // Compared again: the same numbers in a new folder are a new run.
        let again = ran("image-groups-two", "0.2", 2);
        assert_eq!(stale_inputs(&root, &made).unwrap(), [CompareGroups]);
        refresh_notebook(&root, &made.file).unwrap();
        let now = notebook(&root, &made.file).unwrap().unwrap();
        assert_eq!(
            now.inputs.iter().map(|i| &i.file).collect::<Vec<_>>(),
            again.iter().collect::<Vec<_>>()
        );
        assert!(stale_inputs(&root, &now).unwrap().is_empty());
        // A table with the same name from another run isn't loaded twice.
        let twice = create_notebook(
            &root,
            NewNotebook {
                name: "twice".into(),
                files: vec![again[0].clone(), again[0].clone()],
            },
            author,
        );
        assert!(twice.is_err());
    }

    fn chip(method: ChipMethod, target: ChipTarget, spike_in: ChipSpikeIn) -> ChipChoice {
        ChipChoice {
            method,
            antibody: "AR".into(),
            target,
            spike_in,
        }
    }

    /// ChIP-seq, CUT&RUN and CUT&Tag take what Bulk ATAC-seq does, but a
    /// histone mark has no Motifs (Q981), and says so instead of running
    /// the steps around it.
    #[test]
    fn a_histone_marks_guide_takes_no_motifs() {
        use GuidedStepId::*;
        let dir = tempfile::tempdir().unwrap();
        for method in ChipMethod::ALL {
            for target in ChipTarget::ALL {
                let chosen = chip(method, target, ChipSpikeIn::None);
                let analysis = counted_as(GuidedKind::ChipCut, Some(chosen), &[FindPeaks]);
                let said = |step, then: &[GuidedStepId]| {
                    validate_run(dir.path(), &analysis, &asks(step, then))
                        .map_err(|error| error.to_string())
                };
                assert!(said(Quality, &[]).is_ok());
                assert!(said(Changed, &[]).unwrap_err().starts_with("Run Nearby"));
                let with = said(NearbyGenes, &[Changed, Motifs, Pathways]);
                let without = said(NearbyGenes, &[Changed, Pathways]);
                let server = said(FindPeaks, &[]).unwrap_err();
                assert!(server.ends_with("Start on a server stays with the analyst."));
                assert_eq!(server.contains("Motifs"), target.motifs());
                if target.motifs() {
                    assert!(with.is_ok());
                    assert!(without.unwrap_err().contains("without gaps"));
                } else {
                    assert_eq!(with.unwrap_err(), NO_MOTIFS);
                    assert_eq!(said(Motifs, &[]).unwrap_err(), NO_MOTIFS);
                    assert!(without.is_ok());
                }
            }
        }
    }

    proptest::proptest! {
        /// Whatever ran and whatever an agent asks: a request taken holds
        /// only steps of the Guide's list, in its order, each with what it
        /// needs before it.
        #[test]
        fn a_request_taken_never_does_what_the_footer_forbids(
            kind in proptest::sample::select(vec![
                GuidedKind::BulkRnaseq, GuidedKind::BulkAtacseq, GuidedKind::ChipCut,
                GuidedKind::SingleCell, GuidedKind::Rtqpcr, GuidedKind::WesternBlot,
                GuidedKind::Immunofluorescence,
            ]),
            method in proptest::sample::select(ChipMethod::ALL.to_vec()),
            target in proptest::sample::select(ChipTarget::ALL.to_vec()),
            spike_in in proptest::sample::select(ChipSpikeIn::ALL.to_vec()),
            ran in proptest::sample::subsequence(all_steps(), 0..=all_steps().len()),
            asked in proptest::collection::vec(proptest::sample::select(all_steps()), 1..5),
            near in proptest::bool::ANY,
        ) {
            // Half the requests start from what this Guide offers: steps
            // drawn from every Guide are refused for the wrong Guide alone.
            let offered = kind.agent_steps();
            let asked = if near && !offered.is_empty() {
                let at = asked.len() % offered.len();
                offered[at..offered.len().min(at + 1 + asked.len() / 2)].to_vec()
            } else {
                asked
            };
            let dir = tempfile::tempdir().unwrap();
            let chosen = (kind == GuidedKind::ChipCut).then(|| chip(method, target, spike_in));
            let mark = chosen.as_ref().is_some_and(|chosen| !chosen.target.motifs());
            let analysis = counted_as(kind, chosen, &ran);
            let run = asks(asked[0], &asked[1..]);
            if validate_run(dir.path(), &analysis, &run).is_ok() {
                let list = analysis.agent_steps();
                proptest::prop_assert!(!(mark && asked.contains(&GuidedStepId::Motifs)));
                proptest::prop_assert!(asked.iter().all(|step| analysis.step_order().contains(step)));
                let at = list.iter().position(|step| *step == asked[0]).unwrap();
                proptest::prop_assert!(list[at..].starts_with(&asked));
                proptest::prop_assert!(asked.windows(2).all(|pair| analysis.follows(pair[0], pair[1])));
                for (i, step) in asked.iter().enumerate() {
                    if let Some((first, _)) = analysis.waits_for(*step) {
                        proptest::prop_assert!(asked[..i].contains(&first));
                    }
                }
                proptest::prop_assert!(!kind.peaks() || ran.contains(&GuidedStepId::FindPeaks));
            }
        }
    }

    proptest::proptest! {
        /// Whatever ran and whatever an agent asks of single-cell: a
        /// request taken holds only steps an agent may ask for, each with
        /// every step before it run already or run just before by the same
        /// request. So the names are never the agent's, nor passed over.
        #[test]
        fn a_single_cell_request_taken_has_every_earlier_step(
            python in proptest::bool::ANY,
            reads in proptest::bool::ANY,
            ran in proptest::collection::vec(proptest::bool::weighted(0.8), 12),
            from in 0..12usize,
            asked in proptest::collection::vec(0..12usize, 0..5),
            in_order in proptest::bool::ANY,
        ) {
            let dir = tempfile::tempdir().unwrap();
            let language = if python { GuidedLanguage::Python } else { GuidedLanguage::R };
            let order = cells(language, reads, &[]).step_order();
            let finished: Vec<_> = order
                .iter()
                .zip(&ran)
                .filter_map(|(step, ran)| ran.then_some(*step))
                .collect();
            let analysis = cells(language, reads, &finished);
            // Steps in a row, as an agent that reads the Guide asks, or any.
            let asked: Vec<_> = if in_order {
                order.iter().skip(from % order.len()).take(asked.len() + 1).copied().collect()
            } else {
                std::iter::once(from).chain(asked).map(|at| order[at % order.len()]).collect()
            };
            if validate_run(dir.path(), &analysis, &asks(asked[0], &asked[1..])).is_ok() {
                for (i, step) in asked.iter().enumerate() {
                    proptest::prop_assert!(analysis.agent_steps().contains(step));
                    proptest::prop_assert!(*step != GuidedStepId::Names);
                    let at = order.iter().position(|id| id == step).unwrap();
                    let first = order.iter().position(|id| *id == asked[0]).unwrap();
                    for (place, before) in order[..at].iter().enumerate() {
                        // What the request runs clears the steps after it.
                        let kept = place < first && finished.contains(before);
                        proptest::prop_assert!(kept || asked[..i].contains(before));
                    }
                }
            }
        }
    }

    /// Single-cell's notebooks: Quarto in R, Jupyter in Python (B3), with
    /// the tables and the saved cells of that language.
    #[test]
    fn a_single_cell_notebook_is_its_languages_own_and_goes_out_of_date() {
        use GuidedStepId::{Clusters, Markers};
        let author = || GuideAuthor {
            agent: "Codex".into(),
            conversation: "test".into(),
            model: None,
        };
        for (language, object, other, extension) in [
            (
                GuidedLanguage::R,
                "results/sc_clustered.rds",
                "results/sc_clustered.h5ad",
                "qmd",
            ),
            (
                GuidedLanguage::Python,
                "results/sc_clustered.h5ad",
                "results/sc_clustered.rds",
                "ipynb",
            ),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path().canonicalize().unwrap();
            fs::create_dir_all(root.join(".sandhill")).unwrap();
            fs::create_dir_all(root.join("results")).unwrap();
            let table = "results/sc_markers.csv";
            for file in [table, object, other] {
                fs::write(root.join(file), "cluster,gene\n0,CD3D\n").unwrap();
            }
            let mut analysis = cells(language, false, &[Clusters, Markers]);
            for step in &mut analysis.steps {
                step.outputs = match step.id {
                    Clusters => vec![object.into(), other.into()],
                    Markers => vec![table.into()],
                    _ => Vec::new(),
                };
            }
            fs::write(
                root.join(sandhill_proto::GUIDED_RECORD),
                serde_json::to_vec(&analysis).unwrap(),
            )
            .unwrap();
            let new = |name: &str, files: &[&str]| NewNotebook {
                name: name.into(),
                files: files.iter().map(|file| (*file).into()).collect(),
            };
            let refused = create_notebook(&root, new("other", &[other]), author()).unwrap_err();
            assert!(
                refused.to_string().contains("or the saved cells"),
                "{refused}"
            );
            let made = create_notebook(&root, new("t-cells", &[table, object]), author()).unwrap();
            assert_eq!(made.file, format!("notebooks/t-cells.{extension}"));
            assert_eq!(notebook(&root, &made.file).unwrap().as_ref(), Some(&made));
            // One of the analyst's own beside it, by the same name.
            for ending in ["qmd", "ipynb"] {
                let beside = format!("notebooks/t-cells.{ending}");
                assert_eq!(
                    notebook(&root, &beside).unwrap().is_some(),
                    ending == extension
                );
            }
            let source = fs::read_to_string(root.join(&made.file)).unwrap();
            if language == GuidedLanguage::Python {
                let read: serde_json::Value = serde_json::from_str(&source).unwrap();
                let first = read["cells"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|cell| cell["cell_type"] == "code")
                    .unwrap();
                assert_eq!(first["id"], "from-the-guide");
                assert_eq!(read["metadata"]["language_info"]["name"], "python");
                let code: String = first["source"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter_map(|line| line.as_str())
                    .collect();
                assert!(
                    code.contains("import anndata as ad\nimport pandas as pd\n"),
                    "{code}"
                );
                assert!(code.contains(
                    "guide_results[\"results/sc_markers.csv\"] = pd.read_csv(guide_root / \"results/sc_markers.csv\")"
                ), "{code}");
                assert!(
                    code.ends_with("= ad.read_h5ad(guide_root / \"results/sc_clustered.h5ad\")"),
                    "{code}"
                );
            } else {
                assert!(
                    source.contains("```{r}\n#| label: from-the-guide\n"),
                    "{source}"
                );
                assert!(
                    source.contains(
                        "<- readRDS(file.path(guide_root, \"results/sc_clustered.rds\"))\n```\n"
                    ),
                    "{source}"
                );
            }
            assert!(source.contains("# Clusters · run time"), "{source}");
            assert!(stale_inputs(&root, &made).unwrap().is_empty());
            fs::write(root.join(object), "again").unwrap();
            assert_eq!(stale_inputs(&root, &made).unwrap(), [Clusters]);
            refresh_notebook(&root, &made.file).unwrap();
            let read = notebook(&root, &made.file).unwrap().unwrap();
            assert!(stale_inputs(&root, &read).unwrap().is_empty());
            // Its code is in the report in its own language.
            let figure = GuideReportFigure {
                file: "results/figures/extra.png".into(),
                caption: "T cells".into(),
                notebook: made,
                code: "x = 1".into(),
                stale: Vec::new(),
            };
            let report = further_analysis(analysis.kind, "# Cells\n".into(), &[figure]);
            let fence = if language == GuidedLanguage::Python {
                "```python\nx"
            } else {
                "```r\nx"
            };
            assert!(report.contains(fence), "{report}");
        }
    }

    #[test]
    fn a_notebook_on_the_region_counts_goes_out_of_date_when_peaks_are_found_again() {
        let counts = sandhill_proto::ATAC_COUNTS;
        for kind in [GuidedKind::BulkAtacseq, GuidedKind::ChipCut] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path().canonicalize().unwrap();
            fs::create_dir_all(root.join(".sandhill")).unwrap();
            fs::create_dir_all(root.join("results/peaks")).unwrap();
            fs::write(root.join(counts), "region_id\tA\nchr1:1-300\t12\n").unwrap();
            let mut analysis = counted(kind, &[GuidedStepId::FindPeaks]);
            analysis
                .steps
                .iter_mut()
                .find(|step| step.id == GuidedStepId::FindPeaks)
                .unwrap()
                .outputs = vec![counts.into()];
            fs::write(
                root.join(sandhill_proto::GUIDED_RECORD),
                serde_json::to_vec(&analysis).unwrap(),
            )
            .unwrap();
            let made = create_notebook(
                &root,
                NewNotebook {
                    name: "regions".into(),
                    files: vec![counts.into()],
                },
                GuideAuthor {
                    agent: "Codex".into(),
                    conversation: "test".into(),
                    model: None,
                },
            )
            .unwrap();
            assert!(stale_inputs(&root, &made).unwrap().is_empty());
            // The run again hands its counts over hours after the steps.
            fs::write(root.join(counts), "region_id\tA\nchr1:1-250\t9\n").unwrap();
            assert_eq!(
                stale_inputs(&root, &made).unwrap(),
                [GuidedStepId::FindPeaks]
            );
        }
    }

    #[test]
    fn a_notebook_loads_a_region_table_and_goes_out_of_date() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        fs::create_dir_all(root.join(".sandhill")).unwrap();
        fs::create_dir_all(root.join("results/peaks")).unwrap();
        let table = "results/changed_regions.csv";
        fs::write(root.join(table), "region_id,padj\nchr1:1-300,0.01\n").unwrap();
        let mut analysis = counted(GuidedKind::BulkAtacseq, &[GuidedStepId::Changed]);
        analysis
            .steps
            .iter_mut()
            .find(|step| step.id == GuidedStepId::Changed)
            .unwrap()
            .outputs = vec![table.into()];
        fs::write(
            root.join(sandhill_proto::GUIDED_RECORD),
            serde_json::to_vec(&analysis).unwrap(),
        )
        .unwrap();
        let author = GuideAuthor {
            agent: "Claude Code".into(),
            conversation: "test".into(),
            model: None,
        };
        let new = |file: &str| NewNotebook {
            name: "regions".into(),
            files: vec![file.into()],
        };
        let missing = create_notebook(&root, new("results/peaks/regions.bed"), author.clone());
        assert!(missing.is_err(), "not a table a finished step saved");
        let made = create_notebook(&root, new(table), author.clone()).unwrap();
        let source = fs::read_to_string(root.join(&made.file)).unwrap();
        assert!(
            source.contains("# Find changed regions · run time"),
            "{source}"
        );
        assert!(stale_inputs(&root, &made).unwrap().is_empty());
        fs::write(root.join(table), "region_id,padj\nchr1:1-300,0.02\n").unwrap();
        assert_eq!(stale_inputs(&root, &made).unwrap(), [GuidedStepId::Changed]);
        let figure = GuideReportFigure {
            file: "results/figures/extra.png".into(),
            caption: "Widths".into(),
            notebook: made,
            code: String::new(),
            stale: vec![GuidedStepId::Changed],
        };
        assert_eq!(
            figure_caption(analysis.kind, &figure),
            "Widths (Made before Find changed regions last ran.)"
        );
    }

    #[test]
    fn server_steps_and_skipping_steps_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path());
        let analysis = guided::read(&root).unwrap();
        let mut run = GuideRunRequest {
            step: GuidedStepId::CountReads,
            changes: GuideChanges::default(),
            then: vec![],
        };
        assert!(validate_run(&root, &analysis, &run).is_err());
        run.step = GuidedStepId::Quality;
        run.then = vec![GuidedStepId::Pathways];
        assert!(validate_run(&root, &analysis, &run).is_err());
        run.then.insert(0, GuidedStepId::Changed);
        assert!(validate_run(&root, &analysis, &run).is_ok());
    }
}
