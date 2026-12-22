//! Phase B's local Guide work. The app, which owns the Guide's forms and
//! runs, is the only place that can answer a run request.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result, ensure};
use sandhill_proto::{
    GuideAuthor, GuideNotebook, GuideNotebookInput, GuideReportFigure, GuideRunRequest,
    GuidedAnalysis, GuidedKind, GuidedStatus, GuidedStep, GuidedStepId,
};
use serde::Deserialize;

use super::{folder, guide_ai, guided};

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

/// Why another Guide's agent can't run its steps or make a notebook.
pub(crate) const NOT_YET: &str = "Guide runs and notebooks are available in the Guides for Bulk RNA-seq, Bulk ATAC-seq, ChIP-seq, CUT&RUN and CUT&Tag, RT-qPCR, Western blot and Immunofluorescence, with Claude Code or Codex.";

/// Why a histone mark's analysis takes no request for Motifs (Q981). The
/// tools were listed when the conversation began, so one can still come.
const NO_MOTIFS: &str = "This analysis has no Motifs step: its antibody is against a histone mark, and motifs are looked for only with a transcription factor.";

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
        .and_then(|name| name.strip_suffix(".qmd"))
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
        Ok(value) => Ok(Some(serde_json::from_slice(&value)?)),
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
            .filter(|file| file.starts_with(project))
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
            source.starts_with(project),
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

pub fn create_notebook(
    project: &Path,
    request: NewNotebook,
    author: GuideAuthor,
) -> Result<GuideNotebook> {
    use std::io::Write;

    let _lock = guided::record_lock(project)?;
    let analysis = guided::read(project)?;
    ensure!(analysis.kind.agent_works(), "{NOT_YET}");
    let file = format!("notebooks/{}.qmd", request.name.trim());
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
    let mut source = String::from(concat!(
        "## From the Guide\n\n```{r}\n#| label: from-the-guide\n",
        "guide_root <- if (dir.exists(\"results\")) \".\" else \"..\"\n",
        "guide_results <- list()\n",
    ));
    // Each run of this Guide saves into a folder with a new name, so the
    // chunk asks the analysis's record which table is the latest.
    let named = analysis.kind == GuidedKind::Immunofluorescence;
    if named {
        source.push_str(LATEST_TABLE);
    }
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
        let loader = if file.ends_with(".csv") {
            "read.csv"
        } else if file.ends_with(".tsv") {
            "read.delim"
        } else {
            anyhow::bail!("Choose a saved CSV or TSV table.");
        };
        let path = folder::inside(project, &file)?.canonicalize()?;
        ensure!(
            path.starts_with(project),
            "Choose a table inside this analysis."
        );
        let sha256 = guided::file_sha256(&path)?;
        let ran_at_ms = ran_at(step);
        let name = table_name(&file).filter(|_| named).map(str::to_owned);
        let quoted = serde_json::to_string(&file)?;
        let words = format!(
            "# {} · run time {} · SHA-256 {sha256}\n",
            step.id.label_in(analysis.kind),
            ran_at_ms.map_or_else(|| "not recorded".into(), |stamp| stamp.to_string()),
        );
        source.push_str(&words);
        match &name {
            Some(name) => {
                let id = serde_json::to_value(step.id)?;
                let key = serde_json::to_string(name)?;
                ensure!(
                    !inputs
                        .iter()
                        .any(|input: &GuideNotebookInput| input.name.as_ref() == Some(name)),
                    "Two of these tables are both named {name}. Choose one of them."
                );
                source.push_str(&format!(
                    "guide_results[[{key}]] <- {loader}(guide_table({id}, {key}), check.names = FALSE)\n"
                ));
            }
            None => source.push_str(&format!(
                "guide_results[[{quoted}]] <- {loader}(file.path(guide_root, {quoted}), check.names = FALSE)\n"
            )),
        }
        inputs.push(GuideNotebookInput {
            step: step.id,
            file,
            name,
            sha256,
            ran_at_ms,
        });
    }
    source.push_str("```\n");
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
        parent.canonicalize()?.starts_with(project),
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
    figures.retain(|figure| figure.file != file);
    // An earlier report can still refer to the saved picture. Only its
    // inclusion in the next report changes here.
    crate::files::write_atomic(
        &project.join(FIGURES),
        &serde_json::to_vec_pretty(&figures)?,
    )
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
            section.push_str(&format!(
                "<details>\n<summary>Code</summary>\n\n{fence}r\n{}\n{fence}\n\n</details>\n\n",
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
        ChipChoice, ChipMethod, ChipSpikeIn, ChipTarget, GuideChanges, GuidedLanguage,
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
        let report = guided::write_report(&root).unwrap();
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
        remove_figure(&root, &figures[0].file).unwrap();
        let next = guided::write_report(&root).unwrap();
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
        // The Guides an agent can't work say which it can.
        let cells = counted(GuidedKind::SingleCell, &[FindPeaks]);
        assert_eq!(refused(&cells, Quality, &[]), NOT_YET);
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
        // Nor does a Guide an agent can't work make one.
        analysis.kind = GuidedKind::SingleCell;
        fs::write(
            root.join(sandhill_proto::GUIDED_RECORD),
            serde_json::to_vec(&analysis).unwrap(),
        )
        .unwrap();
        fs::remove_file(root.join("notebooks/regions.qmd")).unwrap();
        assert_eq!(
            create_notebook(&root, new(table), author)
                .unwrap_err()
                .to_string(),
            NOT_YET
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
