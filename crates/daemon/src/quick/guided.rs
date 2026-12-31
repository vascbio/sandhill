//! A guided analysis (`docs/design/guided-analysis-plan.md`, section 3): the
//! folder Start an Analysis makes, its record in `.sandhill/analysis.json`,
//! and the report written from that record. The app runs the steps as
//! Quick Tools templates in the project's kernel and saves the record.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::fs;
use std::io::ErrorKind;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use sandhill_proto::{
    AiMethods, DesignStart, GUIDED_RECORD, GeneIds, GeoMatchMethod, GuidedAnalysis,
    GuidedAuthorCounts, GuidedDesign, GuidedDownload, GuidedFigure, GuidedInput, GuidedInputRole,
    GuidedInputsStatus, GuidedKind, GuidedLanguage, GuidedMissingInput, GuidedOutcome, GuidedReads,
    GuidedReportWritten, GuidedStatus, GuidedStep, GuidedStepId, QuickCard, QuickPlot,
    QuickRequest, hex,
};
use sha2::{Digest, Sha256};

use crate::files::write_atomic;

use super::cell_ranger::{self, Matrix};
use super::folder::{self, inside};
use super::staged::Stage;
use super::{run, staged};

/// The record's version this daemon reads and writes.
const VERSION: u32 = 1;
const REPORT: &str = "report.qmd";
/// The Python single-cell Guide's report still runs every step again when
/// it is rendered; the others place what the steps saved.
const RENDER_TIMEOUT: Duration = Duration::from_secs(30 * 60);
/// How much of Quarto's output a failed render gives back.
const RENDER_LINES: usize = 20;

/// Makes `parent/name` for a `kind` analysis of `inputs` and an optional
/// sample `sheet`: `data/` with links to them, `results/`, the Explore card
/// and the record. Returns the folder's canonical path.
pub fn create(
    kind: GuidedKind,
    language: GuidedLanguage,
    parent: &str,
    name: &str,
    inputs: &[String],
    sheet: Option<&str>,
) -> Result<PathBuf> {
    let mut tables = Vec::new();
    let matrices = match (kind, inputs) {
        (GuidedKind::SampleSize, _) => bail!("Start a sample size plan without input files."),
        (GuidedKind::BulkRnaseq, [counts]) => {
            tables.push((GuidedInputRole::Counts, folder::table_path(counts)?));
            Vec::new()
        }
        (GuidedKind::BulkRnaseq, _) => bail!("Choose exactly one count table for bulk RNA-seq."),
        (GuidedKind::Brightfield | GuidedKind::Immunofluorescence, [folder]) => {
            return super::images::create(
                kind,
                parent,
                name,
                &crate::files::resolve(folder)?,
                sheet,
            );
        }
        (GuidedKind::Brightfield | GuidedKind::Immunofluorescence, _) => {
            bail!("Choose a folder of microscope images.")
        }
        (GuidedKind::Rtqpcr, [folder]) => {
            return super::qpcr::create(parent, name, &crate::files::resolve(folder)?);
        }
        (GuidedKind::Rtqpcr, _) => bail!("Choose a folder of a PCR machine's exports."),
        (GuidedKind::WesternBlot, [folder]) => {
            return super::blots::create(parent, name, &crate::files::resolve(folder)?);
        }
        (GuidedKind::WesternBlot, _) => bail!("Choose a folder of blot pictures."),
        (GuidedKind::BulkAtacseq, _) => bail!("Start bulk ATAC-seq from FASTQ files on a server."),
        (GuidedKind::ChipCut, _) => {
            bail!("Start ChIP-seq, CUT&RUN or CUT&Tag from FASTQ files on a server.")
        }
        (GuidedKind::SingleCell, []) => bail!("Choose at least one filtered Cell Ranger matrix."),
        (GuidedKind::SingleCell, paths) => paths
            .iter()
            .map(|path| Matrix::resolve(path))
            .collect::<Result<Vec<_>>>()?,
    };
    if let Some(sheet) = sheet {
        tables.push((GuidedInputRole::SampleSheet, folder::table_path(sheet)?));
    }
    // Compared without case: a Mac's disk usually ignores it.
    if let [(_, counts), (_, sheet)] = tables.as_slice()
        && counts
            .file_name()
            .zip(sheet.file_name())
            .is_some_and(|(a, b)| {
                a.to_string_lossy()
                    .eq_ignore_ascii_case(&b.to_string_lossy())
            })
    {
        bail!(
            "The count table and the sample sheet have the same file name. Rename one of them first."
        );
    }
    create_with_inputs(kind, language, parent, name, |data| {
        let mut linked = Vec::with_capacity(tables.len() + matrices.len());
        let mut names: HashSet<_> = tables
            .iter()
            .filter_map(|(_, path)| path.file_name())
            .map(|name| name.to_string_lossy().to_ascii_lowercase())
            .collect();
        for matrix in matrices {
            let base = matrix.sample_name();
            let mut sample = base.clone();
            for suffix in 2.. {
                if names.insert(sample.to_ascii_lowercase()) {
                    break;
                }
                sample = format!("{base}_{suffix}");
            }
            linked.push(matrix.link_to(data, sample)?);
        }
        for (role, source) in &tables {
            let file_name = source
                .file_name()
                .context("an input has no file name")?
                .to_string_lossy()
                .into_owned();
            let to = data.join(&file_name);
            let source = source.canonicalize()?;
            symlink(&source, &to)
                .with_context(|| format!("cannot link {} into the analysis", source.display()))?;
            linked.push(GuidedInput {
                bytes: None,
                role: *role,
                file: format!("data/{file_name}"),
                sha256: file_sha256(&to)?,
                source: source.to_string_lossy().into_owned(),
                downloaded: None,
                sample: None,
            });
        }
        let card = QuickCard {
            sources: linked.iter().map(|input| input.source.clone()).collect(),
            ..QuickCard::default()
        };
        Ok((linked, card))
    })
}

/// Makes the project around its prepared inputs, removing it if any step fails.
pub(super) fn create_with_inputs(
    kind: GuidedKind,
    language: GuidedLanguage,
    parent: &str,
    name: &str,
    prepare: impl FnOnce(&Path) -> Result<(Vec<GuidedInput>, QuickCard)>,
) -> Result<PathBuf> {
    create_prepared(kind, language, parent, name, |data| {
        let (inputs, card) = prepare(data)?;
        Ok((inputs, card, None))
    })
}

pub(super) fn create_prepared(
    kind: GuidedKind,
    language: GuidedLanguage,
    parent: &str,
    name: &str,
    prepare: impl FnOnce(&Path) -> Result<(Vec<GuidedInput>, QuickCard, Option<GuidedReads>)>,
) -> Result<PathBuf> {
    create_project(
        kind, language, parent, name, None, None, None, false, prepare,
    )
}

/// Makes an analysis from a plan, before sequencing: no inputs yet, the
/// Guide opening on Experiment design
/// (`docs/design/done/experiment-design-plan.md`).
pub fn create_plan(kind: GuidedKind, parent: &str, name: &str) -> Result<PathBuf> {
    create_plan_with(kind, parent, name, None, &[])
}

/// A plan made on this device from another device's plan (Continue on…):
/// its `design` record and Experiment design step, and its `design/`
/// files, copied as they are.
pub fn create_plan_with(
    kind: GuidedKind,
    parent: &str,
    name: &str,
    copied: Option<(GuidedDesign, Option<GuidedStep>)>,
    files: &[sandhill_proto::DesignFile],
) -> Result<PathBuf> {
    if kind == GuidedKind::SampleSize {
        anyhow::ensure!(
            copied.is_none() && files.is_empty(),
            "Start a new sample size plan."
        );
        return create_project(
            kind,
            GuidedLanguage::R,
            parent,
            name,
            None,
            None,
            None,
            false,
            |_| Ok((Vec::new(), QuickCard::default(), None)),
        );
    }
    anyhow::ensure!(
        matches!(
            kind,
            GuidedKind::BulkRnaseq
                | GuidedKind::BulkAtacseq
                | GuidedKind::ChipCut
                | GuidedKind::WesternBlot
                | GuidedKind::Rtqpcr
        ),
        "Only Bulk RNA-seq, Bulk ATAC-seq, ChIP-seq, CUT&RUN, CUT&Tag, Western blot and RT-qPCR can be planned in Sandhill."
    );
    anyhow::ensure!(
        !(kind.bench() && copied.is_some()),
        "A Western blot or RT-qPCR plan stays on This Mac."
    );
    let made = create_project(
        kind,
        GuidedLanguage::R,
        parent,
        name,
        None,
        // A bench plan's record waits, empty, for the export or pictures.
        (kind == GuidedKind::Rtqpcr).then(Default::default),
        (kind == GuidedKind::WesternBlot).then(Default::default),
        true,
        |data| {
            let design = data
                .parent()
                .context("Missing analysis folder.")?
                .join(sandhill_proto::DESIGN_FOLDER);
            fs::create_dir(&design)?;
            for file in files {
                let at = Path::new(&file.path);
                anyhow::ensure!(
                    at.parent() == Some(Path::new(sandhill_proto::DESIGN_FOLDER))
                        && at
                            .file_name()
                            .is_some_and(|n| !n.to_string_lossy().starts_with('.')),
                    "Only the plan's design/ files are copied: {}.",
                    file.path
                );
                use base64::Engine as _;
                let bytes = base64::engine::general_purpose::STANDARD
                    .decode(&file.base64)
                    .with_context(|| format!("{} didn't arrive whole.", file.path))?;
                fs::write(design.join(at.file_name().context("No file name.")?), bytes)?;
            }
            Ok((Vec::new(), QuickCard::default(), None))
        },
    )?;
    if let Some((design, step)) = copied {
        let _record = record_lock(&made)?;
        let mut analysis = read(&made)?;
        let answers = design.answers.clone().map(|a| a.for_kind(kind));
        analysis.design = Some(Box::new(GuidedDesign {
            start: DesignStart::Planned,
            answers,
            compared: Vec::new(),
            sequenced: None,
            continued: None,
            ..design
        }));
        if let Some(step) = step.filter(|step| step.id == GuidedStepId::Design)
            && let Some(at) = analysis
                .steps
                .iter_mut()
                .find(|s| s.id == GuidedStepId::Design)
        {
            *at = step;
        }
        if let Err(error) = save_record(&made, &analysis) {
            let _ = fs::remove_dir_all(&made);
            return Err(error);
        }
    }
    Ok(made)
}

/// The plan's own project records where the analysis continued.
pub fn plan_continued(
    project: &Path,
    continued: sandhill_proto::DesignContinued,
) -> Result<GuidedAnalysis> {
    let _record = record_lock(project)?;
    let mut analysis = read(project)?;
    anyhow::ensure!(
        analysis.waits_for_reads(),
        "This analysis already has its reads or a count table."
    );
    let design = analysis
        .design
        .as_mut()
        .context("This analysis has no Experiment design step.")?;
    if let Some(previous) = &design.continued {
        anyhow::ensure!(
            *previous == continued,
            "This plan already continued on another device."
        );
        return Ok(analysis);
    }
    design.continued = Some(continued);
    save_record(project, &analysis)?;
    Ok(analysis)
}

pub(super) fn create_imaging(
    kind: GuidedKind,
    parent: &str,
    name: &str,
    imaging: sandhill_proto::GuidedImaging,
    prepare: impl FnOnce(&Path) -> Result<(Vec<GuidedInput>, QuickCard)>,
) -> Result<PathBuf> {
    create_project(
        kind,
        GuidedLanguage::R,
        parent,
        name,
        Some(Box::new(imaging)),
        None,
        None,
        false,
        |data| {
            let (inputs, card) = prepare(data)?;
            Ok((inputs, card, None))
        },
    )
}

/// An RT-qPCR analysis around its linked exports and the plates read.
pub(super) fn create_qpcr(
    parent: &str,
    name: &str,
    qpcr: sandhill_proto::GuidedQpcr,
    prepare: impl FnOnce(&Path) -> Result<Vec<GuidedInput>>,
) -> Result<PathBuf> {
    create_project(
        GuidedKind::Rtqpcr,
        GuidedLanguage::R,
        parent,
        name,
        None,
        Some(Box::new(qpcr)),
        None,
        false,
        |data| Ok((prepare(data)?, QuickCard::default(), None)),
    )
}

/// A Western blot analysis around its linked pictures.
pub(super) fn create_blots(
    parent: &str,
    name: &str,
    blots: sandhill_proto::GuidedBlots,
    prepare: impl FnOnce(&Path) -> Result<Vec<GuidedInput>>,
) -> Result<PathBuf> {
    create_project(
        GuidedKind::WesternBlot,
        GuidedLanguage::R,
        parent,
        name,
        None,
        None,
        Some(Box::new(blots)),
        false,
        |data| Ok((prepare(data)?, QuickCard::default(), None)),
    )
}

#[allow(clippy::too_many_arguments)]
fn create_project(
    kind: GuidedKind,
    language: GuidedLanguage,
    parent: &str,
    name: &str,
    imaging: Option<Box<sandhill_proto::GuidedImaging>>,
    qpcr: Option<Box<sandhill_proto::GuidedQpcr>>,
    blots: Option<Box<sandhill_proto::GuidedBlots>>,
    planned: bool,
    prepare: impl FnOnce(&Path) -> Result<(Vec<GuidedInput>, QuickCard, Option<GuidedReads>)>,
) -> Result<PathBuf> {
    anyhow::ensure!(
        kind == GuidedKind::SingleCell || language == GuidedLanguage::R,
        "Only single-cell RNA-seq can use the Python Guide."
    );
    let dest = folder::make_named(parent, name)?;
    let made = (|| {
        let data = dest.join("data");
        fs::create_dir(&data)?;
        fs::create_dir(dest.join("results"))?;
        fs::create_dir(dest.join(".sandhill"))?;
        // Every change to the record holds its lock, its first one too.
        let _record = record_lock(&dest)?;
        if language == GuidedLanguage::Python {
            super::python_run::write_templates(&dest)?;
        }
        let (inputs, card, reads) = prepare(&data)?;
        folder::save_card(&dest, &card)?;
        let mut analysis = GuidedAnalysis {
            version: VERSION,
            kind,
            language,
            name: name.trim().to_string(),
            inputs,
            reads,
            imaging,
            qpcr,
            blots,
            geo_symbol_package: None,
            figure_colours: None,
            steps: Vec::new(),
            report_file: None,
            report_sha256: None,
            // Every new Bulk RNA-seq and ATAC-seq analysis has Experiment
            // design first: answered in a plan, skipped in one made from
            // data (Q844).
            // Western blot and RT-qPCR too, since phase 5.
            design: matches!(
                kind,
                GuidedKind::BulkRnaseq
                    | GuidedKind::BulkAtacseq
                    | GuidedKind::ChipCut
                    | GuidedKind::WesternBlot
                    | GuidedKind::Rtqpcr
            )
            .then(|| {
                Box::new(if planned {
                    GuidedDesign::planned(kind)
                } else {
                    GuidedDesign::new(DesignStart::FromData)
                })
            }),
        };
        analysis.add_missing_steps();
        if analysis.reads.is_some() {
            let confirm = analysis
                .reads
                .as_ref()
                .and_then(|reads| reads.atac.as_ref())
                .is_some_and(|groups| groups.needs_confirmation);
            let reads = analysis
                .steps
                .iter_mut()
                .find(|step| step.id == GuidedStepId::Reads)
                .context("An analysis of reads has no Your reads step.")?;
            if !confirm {
                reads.status = GuidedStatus::Done;
            }
            reads.outputs.push(sandhill_proto::READS_SHEET.into());
        }
        save_record(&dest, &analysis)?;
        Ok(fs::canonicalize(&dest)?)
    })();
    if made.is_err() {
        let _ = fs::remove_dir_all(&dest);
    }
    made
}

/// Use a Count Table Instead…: a plan starts from the count table the
/// facility sent, keeping the plan; its steps become the count table's
/// (Your samples after Experiment design).
pub fn plan_counts(project: &Path, counts: &str) -> Result<GuidedAnalysis> {
    let source = folder::table_path(counts)?.canonicalize()?;
    let _record = record_lock(project)?;
    let mut analysis = read(project)?;
    anyhow::ensure!(
        analysis.waits_for_reads(),
        "This analysis already has its reads or a count table."
    );
    let file_name = source
        .file_name()
        .context("The count table has no file name.")?
        .to_string_lossy()
        .into_owned();
    let to = project.join("data").join(&file_name);
    symlink(&source, &to)
        .with_context(|| format!("cannot link {} into the analysis", source.display()))?;
    analysis.inputs = vec![GuidedInput {
        bytes: None,
        role: GuidedInputRole::Counts,
        file: format!("data/{file_name}"),
        sha256: file_sha256(&to)?,
        source: source.to_string_lossy().into_owned(),
        downloaded: None,
        sample: None,
    }];
    // The reads' steps go; the others keep what they hold.
    let order = analysis.step_order();
    analysis.steps.retain(|step| order.contains(&step.id));
    analysis.add_missing_steps();
    if let Err(error) = save_record(project, &analysis) {
        let _ = fs::remove_file(&to);
        return Err(error);
    }
    let mut card = folder::card(project)?;
    card.sources = vec![source.to_string_lossy().into_owned()];
    folder::save_card(project, &card)?;
    Ok(analysis)
}

/// Reuse input links at their current locations. Copy inputs that the first
/// project owns (including GEO downloads), so either project can be moved.
pub fn start_again(project: &Path, language: GuidedLanguage) -> Result<PathBuf> {
    let analysis = read(project)?;
    anyhow::ensure!(
        analysis.kind == GuidedKind::SingleCell && analysis.language != language,
        "Choose the other language for a single-cell analysis."
    );
    let parent = project
        .parent()
        .and_then(Path::to_str)
        .context("No parent folder for this analysis.")?;
    let base = format!("{} ({})", analysis.name, language.label());
    let mut name = base.clone();
    for suffix in 2.. {
        if Path::new(parent).join(&name).symlink_metadata().is_err() {
            break;
        }
        name = format!("{base} {suffix}");
    }
    let old_card = folder::card(project)?;
    let reads = analysis.reads.clone();
    let copy_counted = reads.is_some();
    if copy_counted {
        anyhow::ensure!(
            analysis.inputs.iter().any(generated_cell_input),
            "Finish counting at least one library before starting again."
        );
    }
    let resolved_project = project.canonicalize()?;
    let result = create_prepared(analysis.kind, language, parent, &name, |data| {
        for input in &analysis.inputs {
            if copy_counted && generated_cell_input(input) {
                continue;
            }
            if copy_counted && input.role == GuidedInputRole::Fastq {
                // The stored counts are usable even if a sequencer disk
                // has been disconnected since the job completed.
                let source = inside(project, &input.file)?;
                let dest = inside(
                    data,
                    input
                        .file
                        .strip_prefix("data/")
                        .context("Invalid read path.")?,
                )?;
                fs::create_dir_all(dest.parent().context("Invalid read path.")?)?;
                symlink(fs::read_link(source)?, dest)?;
                continue;
            }
            let relative = Path::new(&input.file)
                .strip_prefix("data")?
                .to_str()
                .context("Invalid input path")?;
            let dest = inside(data, relative)?;
            let source = inside(project, &input.file)?
                .canonicalize()
                .with_context(|| format!("Find {} before starting again.", input.file))?;
            let outside = !source.starts_with(&resolved_project);
            if outside {
                anyhow::ensure!(
                    input_link(project, input)?.is_some(),
                    "The input is outside the data folder."
                );
            }
            fs::create_dir_all(dest.parent().context("Invalid input path")?)?;
            if outside {
                symlink(source, dest)?;
            } else if matrix_directory(input) {
                let files =
                    cell_ranger::matrix_files(&source).context("Incomplete Cell Ranger matrix.")?;
                // GEO records both the directory and the files it downloaded into it.
                fs::create_dir_all(&dest)?;
                for file in files {
                    let target = dest.join(file);
                    if !target.is_file() {
                        fs::copy(source.join(file), target)?;
                    }
                }
            } else if !dest.is_file() {
                fs::copy(source, dest)?;
            }
        }
        if copy_counted {
            let dest = data.parent().context("Missing analysis folder.")?;
            fs::copy(
                project.join(sandhill_proto::READS_SHEET),
                dest.join(sandhill_proto::READS_SHEET),
            )?;
            fs::copy(
                project.join(sandhill_proto::READS_SCRIPT),
                dest.join(sandhill_proto::READS_SCRIPT),
            )?;
            let mut folders = HashSet::new();
            for input in analysis
                .inputs
                .iter()
                .filter(|input| generated_cell_input(input))
            {
                let relative = Path::new(&input.file)
                    .parent()
                    .context("Invalid library folder.")?;
                folders.insert(relative.to_owned());
                if relative.starts_with("results/reads/samples") {
                    let members = fs::read_to_string(project.join(relative).join("libraries.tsv"))?;
                    for row in members.lines() {
                        let (_, name) = row
                            .split_once('\t')
                            .context("A joined sample has an incomplete library list.")?;
                        anyhow::ensure!(
                            super::reads::run::finished_cell_library(project, name),
                            "A counted library folder has moved."
                        );
                        folders.insert(Path::new("results/reads").join(name));
                    }
                }
            }
            for relative in folders {
                copy_counted_results(&project.join(&relative), &dest.join(&relative))?;
            }
            for step in analysis.steps.iter().filter(|step| reads_step(step.id)) {
                for file in &step.outputs {
                    let source = inside(project, file)?;
                    let copy = inside(dest, file)?;
                    if !copy.exists() {
                        fs::create_dir_all(copy.parent().context("Invalid result folder.")?)?;
                        fs::copy(source, copy)?;
                    }
                }
            }
        }
        Ok((
            analysis.inputs.clone(),
            QuickCard {
                factors: old_card.factors,
                organism: old_card.organism,
                sources: old_card.sources,
                ..Default::default()
            },
            reads,
        ))
    })?;
    if copy_counted {
        let _record = record_lock(&result)?;
        let mut fresh = read(&result)?;
        keep_reads_steps(&mut fresh.steps, &analysis.steps);
        save_record(&result, &fresh)?;
    }
    Ok(result)
}

/// Your reads, Count the reads and Read quality: the steps the reads'
/// job records.
fn reads_step(id: GuidedStepId) -> bool {
    matches!(
        id,
        GuidedStepId::Reads | GuidedStepId::CountReads | GuidedStepId::ReadQuality
    )
}

/// Puts `from`'s reads steps in place of `into`'s, each by its id.
fn keep_reads_steps(into: &mut [GuidedStep], from: &[GuidedStep]) {
    for step in into.iter_mut().filter(|step| reads_step(step.id)) {
        if let Some(kept) = from.iter().find(|kept| kept.id == step.id) {
            *step = kept.clone();
        }
    }
}

fn copy_counted_results(source: &Path, dest: &Path) -> Result<()> {
    anyhow::ensure!(
        source.symlink_metadata()?.is_dir(),
        "A counted library folder has moved."
    );
    fs::create_dir_all(dest)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_dir() {
            copy_counted_results(&entry.path(), &dest.join(entry.file_name()))?;
        } else if kind.is_file() {
            fs::copy(entry.path(), dest.join(entry.file_name()))?;
        }
    }
    Ok(())
}

fn generated_cell_input(input: &GuidedInput) -> bool {
    if input.role != GuidedInputRole::CellRanger {
        return false;
    }
    let Some(sample) = input.sample.as_deref() else {
        return false;
    };
    if sample.is_empty()
        || !matches!(
            Path::new(sample)
                .components()
                .collect::<Vec<_>>()
                .as_slice(),
            [std::path::Component::Normal(_)]
        )
    {
        return false;
    }
    let path = Path::new(&input.file);
    let root = Path::new("results/reads");
    if path == root.join(sample).join(cell_ranger::FILTERED) {
        return true;
    }
    let Ok(relative) = path.strip_prefix(root.join("samples").join(sample)) else {
        return false;
    };
    let mut parts = relative.components();
    use std::path::Component::Normal;
    matches!((parts.next(), parts.next(), parts.next()),
        (Some(Normal(id)), Some(Normal(matrix)), None)
            if matrix == cell_ranger::FILTERED && id.to_str().is_some_and(|id| {
                id.len() == 64 && id.bytes().all(|b| b.is_ascii_hexdigit())
            })
    )
}

/// The project's record.
pub fn read(project: &Path) -> Result<GuidedAnalysis> {
    let path = project.join(GUIDED_RECORD);
    let bytes = fs::read(&path).with_context(|| format!("{} can't be read", path.display()))?;
    let mut analysis: GuidedAnalysis = serde_json::from_slice(&bytes)
        .inspect_err(|error| tracing::warn!(file = %path.display(), %error, "Couldn't parse the analysis record"))
        .with_context(|| format!("Couldn't parse the analysis record {}", path.display()))?;
    // A repeated step in an older record cannot be saved. Keep the first
    // copy, which is the one the Guide's step lookup already used.
    let mut seen = HashSet::new();
    analysis.steps.retain(|step| seen.insert(step.id));
    super::blots::one_control(&mut analysis);
    super::bench_samples::left_out_before(&mut analysis);
    super::images::left_out_before(project, &mut analysis);
    super::images::areas::tissue_before(&mut analysis);
    super::images::control_before(&mut analysis);
    super::images::pixel_before(&mut analysis);
    super::qpcr::out_of_date(project, &mut analysis);
    if analysis.kind.imaging()
        && let Some(step) = analysis
            .steps
            .iter_mut()
            .find(|s| s.id == GuidedStepId::CheckCells)
        && let Some(fixes) = step
            .facts
            .get_mut("corrections")
            .and_then(serde_json::Value::as_object_mut)
    {
        // Older daemons reinserted the field as null after its last fix was undone.
        fixes.retain(|_, rows| !rows.is_null());
    }
    if (analysis.kind == GuidedKind::SingleCell || analysis.reads.is_some())
        && analysis
            .step_order()
            .iter()
            .any(|id| !analysis.steps.iter().any(|step| step.id == *id))
    {
        analysis.add_missing_steps();
    }
    if analysis.kind == GuidedKind::SingleCell
        && analysis.language == GuidedLanguage::R
        && let Some(clusters) = analysis
            .steps
            .iter_mut()
            .find(|step| step.id == GuidedStepId::Clusters)
        && let Some(facts) = clusters.facts.as_object_mut()
    {
        facts.entry("integration_suggested").or_insert_with(|| {
            serde_json::Value::Bool(clusters.checks.iter().any(|check| {
                check.outcome == GuidedOutcome::Warning
                    && check.text.contains("Correct for Sample Differences")
            }))
        });
    }
    Ok(analysis)
}

/// A recorded input's link, not following symlinks in its parent path.
/// Older analyses have regular files or folders here and need no Locate.
pub(super) fn input_link(project: &Path, input: &GuidedInput) -> Result<Option<PathBuf>> {
    if (input.role == GuidedInputRole::Counts && sandhill_proto::generated_counts(&input.file))
        || generated_cell_input(input)
    {
        return Ok(None);
    }
    let at = inside(project, &input.file)?;
    if !at.starts_with(project.join("data")) {
        bail!(
            "{} isn't an input in the analysis's data folder.",
            input.file
        );
    }
    // Check from the project down so we don't read or rename a link
    // through a project subdirectory that has itself become a symlink.
    let mut parent = project.to_path_buf();
    let relative = Path::new(&input.file);
    for part in relative.parent().into_iter().flat_map(Path::components) {
        parent.push(part);
        match fs::symlink_metadata(&parent) {
            Ok(info) if info.is_dir() => {}
            Ok(_) => return Ok(None),
            Err(err) if err.kind() == ErrorKind::NotFound => return Ok(None),
            Err(err) => return Err(err.into()),
        }
    }
    match fs::symlink_metadata(&at) {
        Ok(info) if info.is_symlink() => Ok(Some(at)),
        Ok(_) => Ok(None),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err.into()),
    }
}

fn matrix_directory(input: &GuidedInput) -> bool {
    input.role == GuidedInputRole::CellRanger && Path::new(&input.file).extension().is_none()
}

/// Checks the links without rereading potentially large matrices.
pub fn inputs_status(project: &Path) -> Result<GuidedInputsStatus> {
    links_status(project, &read(project)?)
}

fn links_status(project: &Path, analysis: &GuidedAnalysis) -> Result<GuidedInputsStatus> {
    let mut status = GuidedInputsStatus::default();
    for input in &analysis.inputs {
        let Some(at) = input_link(project, input)? else {
            continue;
        };
        status.linked = true;
        let directory = matrix_directory(input);
        let found = match fs::metadata(&at) {
            Ok(info) if directory => info.is_dir() && cell_ranger::matrix_files(&at).is_some(),
            Ok(info) => info.is_file(),
            Err(err) if err.kind() == ErrorKind::NotFound => false,
            Err(err) => return Err(err.into()),
        };
        if !found {
            status.missing.push(GuidedMissingInput {
                file: input.file.clone(),
                role: input.role,
                source: fs::read_link(&at)?.to_string_lossy().into_owned(),
                sample: input.sample.clone(),
                directory,
            });
        }
    }
    Ok(status)
}

/// Verifies data before replacing a link; the record keeps its original
/// provenance and the link itself records the latest location.
pub fn locate(project: &Path, file: &str, replacement: &str) -> Result<GuidedInputsStatus> {
    const MISMATCH: &str = "This isn't the same file the analysis started with.";
    let _lock = record_lock(project)?;
    let analysis = read(project)?;
    let input = analysis
        .inputs
        .iter()
        .find(|input| input.file == file)
        .context("That file isn't a recorded input of this analysis.")?;
    let at = input_link(project, input)?.context("That input isn't a link.")?;
    anyhow::ensure!(
        input.role != GuidedInputRole::Fastq || !input.sha256.is_empty(),
        "Choose this file again in Your reads. It hasn't been counted yet."
    );
    let chosen = Path::new(replacement);
    if !chosen.is_absolute() {
        bail!("Choose a file or folder with a full path.");
    }
    let target = chosen
        .canonicalize()
        .with_context(|| format!("{replacement} can't be found."))?;
    if input.role == GuidedInputRole::CellRanger {
        cell_ranger::reject_raw(chosen)?;
        cell_ranger::reject_raw(&target)?;
    }
    let sha256 = if matrix_directory(input) {
        let files = cell_ranger::matrix_files(&target).context(MISMATCH)?;
        for name in files {
            cell_ranger::reject_raw(&target.join(name).canonicalize()?)?;
        }
        cell_ranger::matrix_sha256(&target, Some(files))?
    } else if target.is_file() {
        file_sha256(&target)?
    } else {
        bail!("{MISMATCH}");
    };
    if sha256 != input.sha256 {
        bail!("{MISMATCH}");
    }

    let tmp = at.with_file_name(format!(".locate-{}", uuid::Uuid::new_v4().simple()));
    symlink(&target, &tmp)?;
    if let Err(err) = fs::rename(&tmp, &at) {
        let _ = fs::remove_file(&tmp);
        return Err(err).with_context(|| format!("cannot replace the link for {file}"));
    }
    links_status(project, &analysis)
}

/// Saves what the app ran. The name, inputs, GEO symbol source and report
/// last written stay the daemon's. A GMT file named by a request from
/// outside the folder is kept by its copy in `data/`,
/// so the report runs anywhere.
pub fn save(project: &Path, mut analysis: GuidedAnalysis) -> Result<()> {
    let _lock = record_lock(project)?;
    let stored = read(project)?;
    if analysis.version != VERSION {
        bail!(
            "This analysis is from another version of Sandhill (version {}), so it can't be saved.",
            analysis.version
        );
    }
    if analysis.kind != stored.kind {
        bail!("An analysis can't change its kind.");
    }
    anyhow::ensure!(
        analysis.language == stored.language,
        "Choose Start Again to change the language of an analysis."
    );
    let kind = analysis.kind;
    if !analysis
        .steps
        .iter()
        .map(|step| step.id)
        .eq(stored.step_order().iter().copied())
    {
        let labels: Vec<String> = stored
            .step_order()
            .iter()
            .map(|id| id.label().to_string())
            .collect();
        bail!(
            "The steps of {} analysis are {}, in that order.",
            sandhill_proto::with_article(kind.label()),
            run::listed(&labels)
        );
    }
    settle_steps(project, &mut analysis.steps)?;
    if stored.kind.imaging() {
        bail!("Use the imaging requests to save this analysis.");
    }
    if stored.reads.is_some() {
        // The background job can finish while the Guide is saving Your
        // samples. Its steps and provenance are authoritative.
        keep_reads_steps(&mut analysis.steps, &stored.steps);
    }
    // Experiment design is the daemon's: its answers and its step change
    // only through GuidedDesignSave and GuidedDesignSheet.
    if let (Some(design), Some(kept)) = (
        analysis
            .steps
            .iter_mut()
            .find(|step| step.id == GuidedStepId::Design),
        stored
            .steps
            .iter()
            .find(|step| step.id == GuidedStepId::Design),
    ) {
        *design = kept.clone();
    }
    super::step_result::keep_written(&mut analysis, &stored);
    save_record(
        project,
        &GuidedAnalysis {
            name: stored.name,
            inputs: stored.inputs,
            design: stored.design,
            reads: stored.reads,
            imaging: stored.imaging,
            // RT-qPCR's and Western blot's records change only through
            // their own calls.
            qpcr: stored.qpcr,
            blots: stored.blots,
            geo_symbol_package: stored.geo_symbol_package,
            report_file: stored.report_file,
            report_sha256: stored.report_sha256,
            ..analysis
        },
    )
}

/// Checks that the steps' files lie in the project, and keeps their
/// requests with names relative to it.
fn settle_steps(project: &Path, steps: &mut [GuidedStep]) -> Result<()> {
    for output in steps.iter().flat_map(|step| &step.outputs) {
        if inside(project, output).is_err() {
            bail!("{output} isn't a file in the analysis folder.");
        }
    }
    for step in &*steps {
        if step
            .figures
            .iter()
            .any(|figure| !run::figure_file(&figure.file) || !step.outputs.contains(&figure.file))
        {
            bail!(
                "A figure in {} isn't a step output in results/figures.",
                step.id.label()
            );
        }
    }
    for request in steps.iter_mut().flat_map(|step| step.requests.iter_mut()) {
        if let Ok(kept) = run::recorded(project, request) {
            *request = kept;
        }
    }
    Ok(())
}

/// What a run that the daemon carries does to the record.
pub(super) struct Change<T> {
    pub made: T,
    pub saves: bool,
    /// The run's files, which go into their places with it.
    pub files: Option<Stage>,
    /// The project's files that go as they do: figures of what they replace.
    pub takes: Vec<String>,
}

impl<T> Change<T> {
    pub fn none(made: T) -> Self {
        Self {
            made,
            saves: false,
            files: None,
            takes: Vec::new(),
        }
    }
}

/// Changes the record for a run that the daemon carries.
pub(super) fn write_run<T>(
    project: &Path,
    change: impl FnOnce(&mut GuidedAnalysis) -> Result<Change<T>>,
) -> Result<T> {
    let _lock = record_lock(project)?;
    let mut analysis = read(project)?;
    anyhow::ensure!(
        analysis.version == VERSION,
        "This analysis is from another version of Sandhill (version {}), so it can't be saved.",
        analysis.version
    );
    let change = change(&mut analysis)?;
    if change.saves {
        settle_steps(project, &mut analysis.steps)?;
        match change.files {
            Some(files) => {
                let record = serde_json::to_vec_pretty(&analysis)?;
                files.publish(Some(&record), change.takes)?;
            }
            None => save_record(project, &analysis)?,
        }
    }
    Ok(change.made)
}

/// Records a successful organism-package lookup for a downloaded count table.
pub(crate) fn record_geo_symbol_package(
    project: &Path,
    request: &QuickRequest,
    package: &str,
) -> Result<()> {
    if !project.join(GUIDED_RECORD).is_file() {
        return Ok(());
    }
    let _lock = record_lock(project)?;
    let mut analysis = read(project)?;
    let Some((counts, _)) = analysis.downloaded_counts() else {
        return Ok(());
    };
    let used_for_counts = match request {
        QuickRequest::LoadGeoCounts {
            file,
            annotation: None,
            fallback_organism: Some(organism),
            ..
        } => file == &counts.file && sandhill_proto::symbols_package(organism) == Some(package),
        QuickRequest::Symbols {
            table,
            ids,
            organism,
            ..
        } if (*ids == GeneIds::Entrez
            || counts.role == GuidedInputRole::AuthorCounts && *ids == GeneIds::Ensembl)
            && sandhill_proto::symbols_package(organism) == Some(package) =>
        {
            folder::card(project)?
                .tables
                .iter()
                .any(|known| &known.name == table && known.file == counts.file)
        }
        _ => false,
    };
    if used_for_counts && analysis.geo_symbol_package.as_deref() != Some(package) {
        analysis.geo_symbol_package = Some(package.to_owned());
        save_record(project, &analysis)?;
    }
    Ok(())
}

/// Writes the report from the record, dated today, never over a report the
/// user changed, and records it as the Report step's output.
pub fn write_report(project: &Path) -> Result<GuidedReportWritten> {
    // Counted projects from before Read quality already have the measurements.
    let mut compared = None;
    let mut compared_figure = None;
    if read(project)?.reads.is_some() {
        super::reads::run::read_quality(project)?;
        // Both counts: the comparison's paragraph and picture, when ticked.
        let analysis = read(project)?;
        compared = super::reads::compare::report_paragraph(project, &analysis);
        compared_figure = super::reads::compare::report_figure(project, &analysis);
    }
    let _lock = record_lock(project)?;
    let mut analysis = read(project)?;
    if analysis.kind == GuidedKind::BulkAtacseq
        && let Some(reads) = &analysis.reads
        && let Some(step) = analysis.steps.iter_mut().find(|step| {
            step.id == GuidedStepId::ReadQuality
                && matches!(step.status, GuidedStatus::Done | GuidedStatus::Warning)
                && step
                    .figures
                    .iter()
                    .all(|figure| !project.join(&figure.file).is_file())
        })
    {
        step.set_figures(super::reads::pipeline::atac_quality::figures_for_report(
            project, reads,
        ));
    }
    match analysis.language {
        GuidedLanguage::R => run::write_templates(project)?,
        GuidedLanguage::Python => super::python_run::write_templates(project)?,
    }
    let today = super::record::today();
    let exists = |file: &str| project.join(file).is_file();
    let text = report_text_in(
        &analysis,
        &today,
        compared.as_deref(),
        compared_figure.as_ref(),
        &exists,
    );
    let further = super::guide_work::report_figures(project)?;
    let text = super::guide_work::further_analysis(analysis.kind, text, &further);
    let file = report_target(project, &analysis)?;
    write_atomic(&project.join(&file), text.as_bytes())
        .with_context(|| format!("cannot write {file}"))?;
    // Bulk RNA-seq and ATAC-seq: the slides' source, the methods to paste
    // and the scripts, beside the report.
    let mut beside = Vec::new();
    let mut scripts = None;
    if super::report_bulk::applies(&analysis) {
        let before: Vec<String> = analysis
            .steps
            .iter()
            .find(|step| step.id == GuidedStepId::Report)
            .map(|step| step.outputs.clone())
            .unwrap_or_default();
        beside = super::report_bulk::write_beside(
            project,
            &analysis,
            &file,
            &today,
            compared.as_deref(),
            compared_figure.as_ref(),
            &before,
        )?;
        scripts = Some(super::report_bulk::SCRIPTS.to_owned());
    }
    let earlier = analysis.report_file.clone();
    analysis.report_sha256 = Some(hex(&Sha256::digest(text.as_bytes())));
    analysis.report_file = Some(file.clone());
    let done = completed_steps(&analysis);
    let methods = shown_methods(&analysis, &done, compared.as_deref(), !further.is_empty());
    let ai = ai_methods(&analysis, &done, !further.is_empty());
    if let Some(step) = analysis
        .steps
        .iter_mut()
        .find(|step| step.id == GuidedStepId::Report)
    {
        step.status = GuidedStatus::Done;
        if analysis.kind.imaging() {
            step.outputs
                .retain(|old| earlier.as_ref() != Some(old) && !old.ends_with(".html"));
            step.outputs.push(file.clone());
            // Its page puts the steps' own Methods together.
            if step.facts.is_object() {
                step.facts[AI_METHODS] = serde_json::json!(ai);
            }
        } else {
            step.outputs = vec![file.clone()];
            step.outputs.extend(beside);
            step.methods = methods;
        }
    }
    save_record(project, &analysis)?;
    Ok(GuidedReportWritten {
        file,
        rendered: None,
        slides: None,
        scripts,
        note: None,
    })
}

/// Adds the rendered page to the Report step's outputs.
pub fn mark_rendered(project: &Path, html: &str) -> Result<()> {
    let _lock = record_lock(project)?;
    let mut analysis = read(project)?;
    if let Some(step) = analysis
        .steps
        .iter_mut()
        .find(|step| step.id == GuidedStepId::Report)
        && !step.outputs.iter().any(|output| output == html)
    {
        step.outputs.push(html.to_string());
    }
    save_record(project, &analysis)
}

/// What to say when the Bulk Guides' report was written but there is no
/// Quarto for its page and slides.
pub fn no_quarto_slides() -> String {
    "Quarto isn't installed, so the HTML page and the slides weren't made; report.qmd, methods.txt and the scripts were written. Install Quarto from https://quarto.org/docs/get-started/, then write the report again.".into()
}

/// What to say when there is no Quarto to render `file` with.
pub fn no_quarto(file: &str) -> String {
    format!(
        "Quarto isn't installed, so {file} was written but not made into a web page. Install Quarto from https://quarto.org/docs/get-started/, then render again."
    )
}

/// Quarto's environment for rendering: the project's, the `PATH` kernels
/// get, and the R of the project's R kernel when it is known.
pub fn render_env(project: &Path, r: Option<&Path>) -> Vec<(String, String)> {
    let mut env = crate::preview::env(project);
    // As kernels get it: the project's env files first.
    if !env.iter().any(|(key, _)| key == "PATH")
        && let Some(path) = crate::paths::program_path()
    {
        env.push(("PATH".into(), path.to_string_lossy().into_owned()));
    }
    // Quarto runs the Rscript in QUARTO_R's folder.
    if let Some(rscript) = r
        .map(|r| r.with_file_name("Rscript"))
        .filter(|rscript| rscript.is_file())
    {
        env.push(("QUARTO_R".into(), rscript.to_string_lossy().into_owned()));
    }
    env
}

/// Runs `quarto render` of `file` in the project. Returns the page,
/// relative to the project.
pub async fn render(
    project: &Path,
    file: &str,
    quarto: &Path,
    env: Vec<(String, String)>,
) -> Result<String> {
    render_to(project, file, "html", quarto, env).await
}

/// Runs `quarto render` of `file`, whose header names its format, and
/// returns what it made, `file` with the extension `made`.
pub async fn render_to(
    project: &Path,
    file: &str,
    made: &str,
    quarto: &Path,
    env: Vec<(String, String)>,
) -> Result<String> {
    let mut command = tokio::process::Command::new(quarto);
    command
        .arg("render")
        .arg(file)
        .current_dir(project)
        .envs(env)
        .envs(crate::preview::conda_env(quarto))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let output = match tokio::time::timeout(RENDER_TIMEOUT, command.output()).await {
        Ok(output) => output.with_context(|| format!("cannot run {}", quarto.display()))?,
        Err(_) => {
            bail!("Quarto took more than 30 minutes to render {file}, so Sandhill stopped it.")
        }
    };
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let said = if stderr.trim().is_empty() {
            String::from_utf8_lossy(&output.stdout)
        } else {
            stderr
        };
        bail!(
            "Quarto couldn't render {file}:\n{}",
            last_lines(&said, RENDER_LINES)
        );
    }
    let html = Path::new(file)
        .with_extension(made)
        .to_string_lossy()
        .into_owned();
    if !project.join(&html).is_file() {
        bail!("Quarto finished, but {html} isn't there.");
    }
    Ok(html)
}

fn last_lines(text: &str, most: usize) -> String {
    let lines: Vec<&str> = text.trim_end().lines().collect();
    lines[lines.len().saturating_sub(most)..].join("\n")
}

/// `report_file` when it is still as Sandhill wrote it (or gone), else the
/// first free `report-N.qmd`.
pub(super) fn report_target(project: &Path, analysis: &GuidedAnalysis) -> Result<String> {
    let last = analysis
        .report_file
        .as_deref()
        .filter(|file| report_name(file))
        .unwrap_or(REPORT);
    let changed = match fs::read(project.join(last)) {
        Ok(bytes) => {
            analysis.report_sha256.as_deref() != Some(hex(&Sha256::digest(&bytes)).as_str())
        }
        Err(err) if err.kind() == ErrorKind::NotFound => false,
        Err(err) => return Err(err).with_context(|| format!("cannot read {last}")),
    };
    if !changed {
        return Ok(last.to_string());
    }
    let mut n = 2u32;
    loop {
        let name = format!("report-{n}.qmd");
        if fs::symlink_metadata(project.join(&name)).is_err() {
            return Ok(name);
        }
        n += 1;
    }
}

/// `report.qmd` or `report-N.qmd`: the only files a report goes to.
fn report_name(file: &str) -> bool {
    file == REPORT
        || file
            .strip_prefix("report-")
            .and_then(|rest| rest.strip_suffix(".qmd"))
            .is_some_and(|n| n.parse::<u32>().is_ok_and(|n| n >= 2))
}

fn author_counts_method(download: &GuidedDownload, authors: &GuidedAuthorCounts) -> String {
    let files = if authors.files.len() == 1 {
        "file"
    } else {
        "files"
    };
    let kind = if authors.rounded_from.is_some() {
        "Estimated counts"
    } else {
        "Raw counts"
    };
    let mut text = format!(
        "{kind} were downloaded from the authors' {files} on GEO ({}) on {}.",
        download.accession, download.date
    );
    if let Some(tool) = &authors.rounded_from {
        write!(
            text,
            " {} estimated counts were rounded to whole numbers before analysis.",
            heading(tool)
        )
        .expect("writing to a string cannot fail");
    }
    let mut methods = [0; 6];
    for column in &authors.matches {
        methods[match column.method {
            GeoMatchMethod::Exact => 0,
            GeoMatchMethod::Normalized => 1,
            GeoMatchMethod::SampleFile => 2,
            GeoMatchMethod::Guess => 3,
            GeoMatchMethod::User => 4,
            GeoMatchMethod::Ai => 5,
        }] += 1;
    }
    text.push_str(" Columns were matched to GEO's samples as listed in the samples sheet");
    if !authors.matches.is_empty() {
        let matching = methods.into_iter().zip([
            "exact",
            "ignoring case and punctuation",
            "from the GEO sample's file",
            "Sandhill suggestions confirmed",
            "chosen by the user",
            "AI suggestions accepted",
        ]);
        text.push_str(" (");
        for (index, (count, label)) in matching.filter(|(count, _)| *count > 0).enumerate() {
            if index != 0 {
                text.push_str("; ");
            }
            write!(text, "{label}: {count}").expect("writing to a string cannot fail");
        }
        text.push(')');
    }
    text.push_str(".\n\n");
    for file in &authors.files {
        writeln!(
            text,
            "- {}: {} (SHA-256 `{}`).",
            heading(&file.name),
            heading(&file.url),
            file.sha256
        )
        .expect("writing to a string cannot fail");
    }
    text
}

fn geo_tenx_method(analysis: &GuidedAnalysis) -> Option<String> {
    let mut files = analysis
        .inputs
        .iter()
        .filter(|input| input.role == GuidedInputRole::CellRanger)
        .filter_map(|input| input.downloaded.as_ref().map(|source| (input, source)));
    let first = files.next()?;
    let mut text = format!(
        "Filtered 10x files were downloaded from NCBI GEO ({}) on {}.\n\n",
        first.1.accession, first.1.date
    );
    for (input, source) in std::iter::once(first).chain(files) {
        writeln!(
            text,
            "- `{}`: {} (download SHA-256 `{}`).",
            input.file,
            heading(&input.source),
            source.sha256,
        )
        .expect("writing to a string cannot fail");
    }
    Some(text)
}

/// The report, in Quarto markdown: a section for each step done, with the
/// figures the step saved (the Python single-cell Guide's are drawn again
/// when it is rendered).
pub fn report_text(analysis: &GuidedAnalysis, date: &str) -> String {
    report_text_with(analysis, date, None)
}

/// The report, with the comparison's paragraph after the counting's methods
/// when an analysis with both counts has it ticked.
pub fn report_text_with(analysis: &GuidedAnalysis, date: &str, compared: Option<&str>) -> String {
    report_text_in(analysis, date, compared, None, &|_| true)
}

fn report_fastqs(analysis: &GuidedAnalysis, exists: &dyn Fn(&str) -> bool) -> Vec<Vec<String>> {
    analysis
        .inputs
        .iter()
        .filter(|input| input.role == GuidedInputRole::Fastq)
        .map(|input| {
            let issue = analysis
                .reads
                .as_ref()
                .and_then(|reads| reads.fastq_checksum_issues.as_ref())
                .and_then(|issues| issues.get(&input.file));
            let sha = if let Some(issue) = issue {
                format!("not computed: {}", issue.reason())
            } else if !input.sha256.is_empty() {
                input.sha256.clone()
            } else if !exists(&input.file) {
                "not computed: file moved or was removed".into()
            } else {
                "not computed: no checksum was recorded for this run".into()
            };
            vec![input.file.clone(), sha]
        })
        .collect()
}

/// The report as `write_report` writes it: `exists` says whether a project
/// file is there, and `compared_figure` is the two countings' picture.
/// The Bulk RNA-seq and ATAC-seq Guides in R place what their steps saved,
/// with the code shown but not run (`docs/design/report-slides-plan.md`),
/// and so does the single-cell Guide in R (Juanjose, 2026-12-12, Q1271,
/// `docs/design/performance-plan.md`).
pub(crate) fn report_text_in(
    analysis: &GuidedAnalysis,
    date: &str,
    compared: Option<&str>,
    compared_figure: Option<&GuidedFigure>,
    exists: &dyn Fn(&str) -> bool,
) -> String {
    let python = analysis.language == GuidedLanguage::Python;
    let single_cell = analysis.kind == GuidedKind::SingleCell && !python;
    let placed = single_cell || super::report_bulk::applies(analysis);
    let engine = if python {
        super::python_report::HEADER
    } else {
        ""
    };
    let daemon = if python { "  daemon: false\n" } else { "" };
    let summary = if placed {
        "    code-summary: \"Code (not run here)\"\n"
    } else {
        ""
    };
    let mut out = format!(
        "---\ntitle: {}\n{engine}format:\n  html:\n    code-fold: true\n{summary}    embed-resources: true\nexecute:\n{daemon}  warning: false\n  message: false\n---\n\n",
        // JSON's quoting is also YAML's.
        serde_json::to_string(&analysis.name).expect("a string always serializes")
    );
    let full_pipeline = analysis.kind.peaks()
        || analysis
            .reads
            .as_ref()
            .is_some_and(|reads| reads.pipeline.is_some() || reads.fastq_checksum_issues.is_some());
    let mut inputs: Vec<String> = analysis
        .inputs
        .iter()
        .filter(|input| !full_pipeline || input.role != GuidedInputRole::Fastq)
        .filter(|input| input.role != GuidedInputRole::CellRanger || input.sample.is_some())
        .map(|input| {
            let role = match input.role {
                GuidedInputRole::Counts => "the count table",
                GuidedInputRole::AuthorCounts => "the authors' count table",
                GuidedInputRole::SampleSheet => "the sample sheet",
                GuidedInputRole::CellRanger => "a filtered Cell Ranger matrix",
                GuidedInputRole::SeriesMatrix => "the GEO series matrix",
                GuidedInputRole::GeneAnnotation => "the GEO gene annotation",
                GuidedInputRole::Fastq => "a FASTQ read file",
                GuidedInputRole::MicroscopeImage => "a microscope image",
                GuidedInputRole::PcrExport => "a PCR machine's export",
                GuidedInputRole::BlotPicture => "a blot picture",
            };
            let sha = input.sha256.get(..12).unwrap_or(&input.sha256);
            format!("{role} `{}` (SHA-256 `{sha}`)", input.file)
        })
        .collect();
    let fastqs = if full_pipeline {
        report_fastqs(analysis, exists)
    } else {
        Vec::new()
    };
    if !fastqs.is_empty() {
        inputs.insert(0, "the FASTQ files below".into());
    }
    out.push_str(&format!(
        "{} {} analysis made with Sandhill, reported on {date}, from {}.\n\n",
        // "An RT-qPCR analysis".
        if analysis.kind == GuidedKind::Rtqpcr {
            "An"
        } else {
            "A"
        },
        analysis.kind.label(),
        run::listed(&inputs)
    ));
    if !fastqs.is_empty() {
        out.push_str(&super::design::markdown_table(
            &["FASTQ file", "SHA-256"],
            &fastqs,
        ));
        out.push('\n');
    }
    if single_cell {
        out.push_str(SC_PLACED_NOTE);
        if integrated(analysis) {
            out.push_str(SC_INTEGRATED_NOTE);
        }
        out.push_str(":::\n\n");
    } else if placed {
        out.push_str(PLACED_NOTE);
    } else if python {
        out.push_str(super::python_report::SETUP);
    } else {
        out.push_str("```{r}\n#| label: setup\nsource(\".sandhill/quick.R\")\n```\n\n");
    }

    let done = completed_steps(analysis);
    let comparisons = comparison_of_tables(analysis);
    for step in &done {
        let label = step.id.label_in(analysis.kind);
        out.push_str(&format!(
            "## {label}\n\n{}\n\n",
            explanation_for(analysis, step.id)
        ));
        if analysis.kind == GuidedKind::Brightfield && step.id == GuidedStepId::FindCells {
            out.push_str("Fields were prepared for manual grading. No automatic nucleus finder was used.\n\n");
        } else if let Some(sentence) = step.sentence.as_deref().filter(|s| !s.trim().is_empty()) {
            out.push_str(&format!("{}\n\n", sentence.trim()));
        }
        if !step.checks.is_empty() {
            for check in &step.checks {
                let label = match check.outcome {
                    GuidedOutcome::Pass => "",
                    GuidedOutcome::Warning => "**Warning:** ",
                    GuidedOutcome::Fail => "**Failed:** ",
                };
                let wording = (step.id == GuidedStepId::ReadQuality)
                    .then(|| {
                        super::reads::pipeline::quality::updated_alignment_wording(&check.text)
                    })
                    .flatten();
                let text = wording.as_deref().unwrap_or(&check.text);
                out.push_str(&format!("- {label}{text}\n"));
            }
            out.push('\n');
        }
        if !step.left_out.is_empty() {
            out.push_str(if step.id == GuidedStepId::Samples {
                "Left out in Your samples:\n\n"
            } else {
                "Samples left out at this step:\n\n"
            });
            for left in &step.left_out {
                // The heading says where already.
                if left.reason.trim().is_empty()
                    || left.reason == super::bench_samples::LEFT_OUT_HERE
                {
                    out.push_str(&format!("- {}\n", left.sample));
                } else {
                    out.push_str(&format!("- {}: {}\n", left.sample, left.reason));
                }
            }
            out.push('\n');
        }
        if python {
            super::python_report::step(&mut out, step);
            continue;
        }
        if single_cell {
            sc_placed_step(&mut out, step, exists);
            continue;
        }
        if placed {
            let extra = compared_figure.filter(|_| step.id == GuidedStepId::ReadQuality);
            placed_step(&mut out, analysis, step, extra, &comparisons, exists);
            continue;
        }
        if step.id == GuidedStepId::ReadQuality {
            for figure in &step.figures {
                if run::figure_file(&figure.file) {
                    out.push_str(&format!("![{}]({})\n\n", figure.label, figure.file));
                }
            }
        }
        if analysis.kind.imaging() {
            if step.id != GuidedStepId::Report {
                for figure in &step.figures {
                    if run::figure_file(&figure.file) {
                        out.push_str(&format!("![{}]({})\n\n", figure.label, figure.file));
                    }
                }
            }
            if let Some(scores) = step.facts["dab_scores"].as_array() {
                out.push_str("Manual DAB grades for research use. Counts are negative, weak, moderate and strong. Only human grades determine the scores.\n\n");
                if let Some(rule) = step.facts["dab_rule"].as_array() {
                    for (label, value) in ["Marker", "Batch", "Eligibility", "Control examples"]
                        .into_iter()
                        .zip(rule)
                    {
                        out.push_str(&format!(
                            "- {label} · {}\n",
                            value
                                .as_str()
                                .unwrap_or("")
                                .replace(['<', '>', '\n', '\r'], " ")
                        ));
                    }
                    out.push('\n');
                }
                out.push_str("| Donor | Field | Region | Counts | Positive (%) | H-score |\n|---|---|---|---|---:|---:|\n");
                for row in scores {
                    let name = |key: &str| {
                        row[key]
                            .as_str()
                            .filter(|s| !s.is_empty())
                            .unwrap_or("All")
                            .replace(['|', '\n', '\r'], " ")
                    };
                    let value = |key: &str| {
                        row[key]
                            .as_f64()
                            .map_or_else(|| "—".into(), |v| format!("{v:.2}"))
                    };
                    out.push_str(&format!(
                        "| {} | {} | {} | {} | {} | {} |\n",
                        name("sample"),
                        name("field"),
                        name("region"),
                        row["counts"],
                        value("percent"),
                        value("h_score")
                    ));
                }
                out.push('\n');
            }
            if step.id == GuidedStepId::PositiveAreas {
                super::images::areas::vessel_count::report(&mut out, &step.facts);
            }
            if let Some(tests) = step
                .facts
                .get("tests")
                .and_then(serde_json::Value::as_array)
            {
                for test in tests {
                    if let Some(sentence) = test["sentence"].as_str() {
                        out.push_str(&format!("- {sentence}\n"));
                    }
                }
                out.push('\n');
            }
        }
        // Each line as steps.R records it; a step that made two or more
        // comparisons gives each its own heading.
        for (comparison, lines) in step_chunks(&step.requests, &comparisons) {
            if let Some(comparison) = comparison {
                out.push_str(&format!("### {comparison}\n\n"));
            }
            for chunk in lines.chunk_by(|a, b| !a.heatmap && !b.heatmap) {
                out.push_str("```{r}\n#| results: hide\n");
                if chunk[0].heatmap {
                    // Match the tallest saved heatmap so all 100 labels fit.
                    out.push_str("#| fig-height: 12.5\n");
                }
                for line in chunk {
                    out.push_str(&line.code);
                    out.push('\n');
                }
                out.push_str("```\n\n");
            }
        }
    }

    // Pathways passed over with fewer than 10 changed (Q1232): the report
    // says so where the step would be.
    if analysis.pathways_skipped().is_some() {
        let things = if analysis.kind.peaks() {
            "regions"
        } else {
            "genes"
        };
        out.push_str(&format!(
            "## {}\n\nSkipped: fewer than {} {things} passed Find changed {things}' cutoffs, so no pathways were tested.\n\n",
            GuidedStepId::Pathways.label_in(analysis.kind),
            sandhill_proto::FEW_CHANGED,
        ));
    }

    if analysis.kind.imaging()
        && let Some(report) = analysis
            .steps
            .iter()
            .find(|s| s.id == GuidedStepId::Report && s.status == GuidedStatus::Done)
    {
        out.push_str("## Pictures for the paper\n\n");
        for figure in &report.figures {
            if run::figure_file(&figure.file) {
                out.push_str(&format!("![{}]({})\n\n", figure.label, figure.file));
            }
        }
        if let Some(file) = report.facts["methods_file"].as_str() {
            out.push_str(&format!("[Methods and display settings]({file})\n\n"));
        }
    }
    // RT-qPCR: the warnings that stay, the wells left out, the MIQE list.
    if analysis.kind == GuidedKind::Rtqpcr {
        super::qpcr::report::sections(analysis, &mut out);
    }
    // Western blot: the warnings that stay, the blot for a figure, the
    // uncropped blots and what journals ask.
    if analysis.kind == GuidedKind::WesternBlot {
        super::blots::report::sections(analysis, &mut out);
    }
    let methods = methods_with(analysis, &done, compared);
    if !methods.is_empty() {
        out.push_str(&format!("## Methods\n\n{}\n\n", methods.join("\n\n")));
    }
    let cited = references(analysis, &methods);
    if !cited.is_empty() {
        out.push_str("## References\n\n");
        for reference in cited {
            out.push_str(&format!("- {reference}\n"));
        }
    }
    out
}

/// The note under the first line of a report that places what the steps
/// saved: what the reader can and can't take from it.
const PLACED_NOTE: &str = "::: {.callout-note}\nThe figures and tables are the ones each step saved when it ran. The code under each figure is how it was drawn; it is shown here, not run again, so changing it here doesn't change the figures. To draw a figure again, run its script in `scripts/`; to run the whole analysis again, run `scripts/00-whole-analysis.R`, which writes into `results-again/`.\n:::\n\n";

/// The same note for the single-cell Guide, which has no scripts folder:
/// `steps.R` is what runs the analysis again.
const SC_PLACED_NOTE: &str = "::: {.callout-note}\nThe figures and tables are the ones each step saved when it ran. The code under each figure is how it was drawn; it is shown here, not run again, so changing it here doesn't change the figures. To run the whole analysis again, run `steps.R`.\n";

/// Added to that note when Clusters integrated several samples (Juanjose,
/// 2026-12-12, Q1277): a run elsewhere does not give every cell the same
/// cluster.
const SC_INTEGRATED_NOTE: &str = "\nThis analysis integrated its samples. Clustering after integration magnifies the last digits of the arithmetic, so a run on another computer, with another R or with another number of threads can put about one cell in a hundred in another cluster, and the numbers after it follow. The numbers here are the ones this analysis saved; Methods names the matrix library and threads that made them.\n";

/// Whether a finished Clusters step integrated the samples.
fn integrated(analysis: &GuidedAnalysis) -> bool {
    completed_steps(analysis)
        .iter()
        .any(|step| step.requests.iter().any(run::integrates))
}

/// A step of the single-cell report (Juanjose, 2026-12-12, Q1271): the
/// figures the step saved, each the file itself with its name under it,
/// then the step's code folded and not run, then its tables as before.
/// Compare conditions and Pathways put each figure under its cell type's
/// heading. Making the report runs no step and writes no result file.
fn sc_placed_step(out: &mut String, step: &GuidedStep, exists: &dyn Fn(&str) -> bool) {
    let name = step.id.label_in(GuidedKind::SingleCell);
    let mut left: Vec<&GuidedFigure> = step
        .figures
        .iter()
        .filter(|figure| super::report_bulk::safe_picture(&figure.file))
        .collect();
    // Places the figures `wanted` picks, in the order the step saved them.
    let mut place = |out: &mut String, wanted: &dyn Fn(&GuidedFigure) -> bool| {
        left.retain(|figure| {
            if !wanted(figure) {
                return true;
            }
            if exists(&figure.file) {
                out.push_str(&format!(
                    "![{}]({})\n\n",
                    heading(&figure.label),
                    figure.file
                ));
            } else {
                out.push_str(&format!(
                    "*Missing: {} ({}). Run {name} again.*\n\n",
                    heading(&figure.label),
                    heading(&figure.file)
                ));
            }
            false
        });
    };
    let code = |out: &mut String| {
        for (_, lines) in step_chunks(&step.requests, &HashMap::new()) {
            out.push_str("```{r}\n#| eval: false\n");
            for line in lines {
                out.push_str(&line.code);
                out.push('\n');
            }
            out.push_str("```\n\n");
        }
    };
    // A table's rows, read from the file the step saved; `read` is the R
    // call around the quoted file name.
    let table = |out: &mut String, file: &str, read: &dyn Fn(&str) -> String| {
        if exists(file) {
            let quoted = serde_json::to_string(file).expect("a string always serializes");
            out.push_str(&format!(
                "```{{r}}\n#| echo: false\nknitr::kable({})\n```\n\n",
                read(&quoted)
            ));
        } else {
            out.push_str(&format!(
                "*Missing: {}. Run {name} again.*\n\n",
                heading(file)
            ));
        }
    };
    let first_rows =
        |quoted: &str| format!("utils::head(utils::read.csv({quoted}, check.names = FALSE))");
    let share = |figure: &GuidedFigure| {
        figure.file.ends_with("-cell-type-shares.png")
            || figure.file.ends_with("-cell-type-share-changes.png")
    };
    match step.id {
        GuidedStepId::Compare => {
            let shares = step.facts["shares"]
                .as_array()
                .is_some_and(|rows| !rows.is_empty());
            place(out, &|figure| {
                !figure.label.starts_with("Volcano: ") && !(shares && share(figure))
            });
            code(out);
            // No table when the samples were all in one condition.
            if step.facts["cell_types"]
                .as_array()
                .is_some_and(|types| !types.is_empty())
            {
                table(
                    out,
                    &format!("{}/summary.csv", run::PSEUDOBULK),
                    &|quoted| format!("utils::read.csv({quoted}, check.names = FALSE)"),
                );
            }
            if shares {
                out.push_str("### Cell-type shares\n\npropeller tests whether each cell type's share changed between conditions, using the samples as replicates.\n\n");
                place(out, &share);
                table(out, &format!("{}/shares.csv", run::PSEUDOBULK), &|quoted| {
                    format!("utils::read.csv({quoted}, check.names = FALSE)")
                });
            }
            for (cell_type, comparisons) in
                cell_types(step).filter(|(_, comparisons)| !comparisons.is_empty())
            {
                out.push_str(&format!("### {}\n\n", heading(cell_type)));
                for comparison in comparisons {
                    let (Some(higher), Some(lower), Some(file)) = (
                        comparison["higher"].as_str(),
                        comparison["lower"].as_str(),
                        comparison["file"].as_str(),
                    ) else {
                        continue;
                    };
                    if !std::path::Path::new(file).starts_with(run::PSEUDOBULK)
                        || inside(Path::new(""), file).is_err()
                    {
                        continue;
                    }
                    if comparisons.len() > 1 {
                        out.push_str(&format!(
                            "#### {} vs {}\n\n",
                            heading(higher),
                            heading(lower)
                        ));
                    }
                    let volcano = format!("Volcano: {cell_type}: {higher} vs {lower}");
                    place(out, &|figure| figure.label == volcano);
                    table(out, file, &first_rows);
                }
            }
        }
        GuidedStepId::Pathways => {
            code(out);
            for pathway in step.facts["pathways"].as_array().into_iter().flatten() {
                let (Some(cell_type), Some(higher), Some(lower), Some(tables)) = (
                    pathway["cell_type"].as_str(),
                    pathway["higher"].as_str(),
                    pathway["lower"].as_str(),
                    pathway["tables"].as_array(),
                ) else {
                    continue;
                };
                out.push_str(&format!(
                    "### {}: {} vs {}\n\n",
                    heading(cell_type),
                    heading(higher),
                    heading(lower)
                ));
                let title = format!("{cell_type}: {higher} vs {lower}");
                // Saved before 2026-12-12: both directions in one figure.
                let both = format!("Pathway enrichment: {title}");
                place(out, &|figure| figure.label == both);
                for saved in tables {
                    let (Some(file), Some(direction)) =
                        (saved["file"].as_str(), saved["direction"].as_str())
                    else {
                        continue;
                    };
                    if !Path::new(file).starts_with(run::SC_PATHWAYS)
                        || inside(Path::new(""), file).is_err()
                    {
                        continue;
                    }
                    let (caption, figure) = match direction {
                        "up" => (
                            format!("Higher in {higher}"),
                            format!("Pathway enrichment, higher in {higher}: {title}"),
                        ),
                        "down" => (
                            format!("Higher in {lower}"),
                            format!("Pathway enrichment, higher in {lower}: {title}"),
                        ),
                        "gsea" => (
                            "Gene set enrichment".to_owned(),
                            format!("Gene set enrichment: {title}"),
                        ),
                        _ => continue,
                    };
                    out.push_str(&format!("#### {}\n\n", heading(&caption)));
                    place(out, &|saved| saved.label == figure);
                    table(out, file, &first_rows);
                }
                if tables.is_empty() {
                    out.push_str("No terms table was made for this comparison.\n\n");
                }
            }
        }
        _ => {
            if step.figures.is_empty()
                && matches!(
                    step.id,
                    GuidedStepId::Quality
                        | GuidedStepId::Clusters
                        | GuidedStepId::Markers
                        | GuidedStepId::Names
                )
            {
                // A step last run before its figures were saved.
                out.push_str(&format!(
                    "*This step's figures were not saved. Run {name} again to add them here.*\n\n"
                ));
            }
            place(out, &|_| true);
            code(out);
            for request in &step.requests {
                let file = match request {
                    QuickRequest::ScMarkers { table, .. } => format!("results/{table}.csv"),
                    QuickRequest::ScNames { .. } => "results/sc_cluster_names.csv".into(),
                    _ => continue,
                };
                table(out, &file, &|quoted| {
                    format!("utils::head(utils::read.csv({quoted}))")
                });
            }
        }
    }
    // A figure no heading took still shows: nothing the step saved is dropped.
    place(out, &|_| true);
}

/// A step of a report that places what the steps saved: its pictures with
/// their comparison, then its code folded and not run, then the first rows
/// of its tables.
fn placed_step(
    out: &mut String,
    analysis: &GuidedAnalysis,
    step: &GuidedStep,
    extra: Option<&GuidedFigure>,
    comparisons: &HashMap<String, String>,
    exists: &dyn Fn(&str) -> bool,
) {
    let name = step.id.label_in(analysis.kind);
    let figures: Vec<(&GuidedFigure, Option<String>)> = step
        .figures
        .iter()
        .chain(extra)
        .filter(|figure| super::report_bulk::safe_picture(&figure.file))
        .map(|figure| {
            let comparison = super::report_bulk::figure_comparison(step, figure, comparisons);
            (figure, comparison)
        })
        .collect();
    let place = |out: &mut String, figure: &GuidedFigure, comparison: Option<&String>| {
        let mut caption = figure.label.clone();
        if let Some(comparison) = comparison {
            caption.push_str(&format!(" · {comparison}"));
        }
        if exists(&figure.file) {
            out.push_str(&format!("![{}]({})\n\n", heading(&caption), figure.file));
        } else {
            out.push_str(&format!(
                "*Missing: {} ({}). Run {name} again.*\n\n",
                heading(&caption),
                heading(&figure.file)
            ));
        }
    };
    let code = |out: &mut String, lines: &[ReportLine]| {
        out.push_str("```{r}\n#| eval: false\n");
        for line in lines {
            out.push_str(&line.code);
            out.push('\n');
        }
        out.push_str("```\n\n");
    };
    // A step that made two or more comparisons gives each its own heading,
    // with its figures and then its code.
    let chunks = step_chunks(&step.requests, comparisons);
    let headed = chunks.iter().any(|(comparison, _)| comparison.is_some());
    for (figure, comparison) in &figures {
        if !headed || comparison.is_none() {
            place(out, figure, comparison.as_ref());
        }
    }
    for (comparison, lines) in &chunks {
        if let Some(comparison) = comparison {
            out.push_str(&format!("### {comparison}\n\n"));
            for (figure, of) in &figures {
                if of.as_ref() == Some(comparison) {
                    place(out, figure, of.as_ref());
                }
            }
        }
        code(out, lines);
    }
    // RT-qPCR's tables are tab-separated.
    let tsv = |file: &str| {
        matches!(analysis.kind, GuidedKind::Rtqpcr | GuidedKind::WesternBlot)
            && file.ends_with(".tsv")
    };
    let tables = step.outputs.iter().filter(|file| {
        (file.ends_with(".csv") || tsv(file))
            && !file.ends_with("_normalized.csv")
            && super::report_bulk::safe_table(file)
            && exists(file)
    });
    for file in tables {
        let quoted = serde_json::to_string(file).expect("a string always serializes");
        let read = if tsv(file) { "read.delim" } else { "read.csv" };
        out.push_str(&format!(
            "```{{r}}\n#| echo: false\nknitr::kable(utils::head(utils::{read}({quoted}, check.names = FALSE)))\n```\n\nThe first rows; the whole table is `{file}`.\n\n"
        ));
    }
}

/// The Methods' sentence on the steps an agent asked to run or suggested
/// choices for (Q1326); none when it did neither.
pub(super) fn assisted_method(analysis: &GuidedAnalysis, done: &[&GuidedStep]) -> Option<String> {
    let assisted = done
        .iter()
        .filter_map(|step| {
            let author = step
                .history
                .iter()
                .rev()
                // A stopped run left nothing in the results.
                .filter(|entry| entry.stopped_ms.is_none())
                .find_map(|entry| entry.author.as_ref())?;
            let agent = match author.model.as_deref() {
                Some(model) if !model.is_empty() => {
                    format!("{} ({})", author.agent, heading(model))
                }
                _ => author.agent.clone(),
            };
            Some(format!("{} by {agent}", step.id.label_in(analysis.kind)))
        })
        .collect::<Vec<_>>();
    (!assisted.is_empty()).then(|| {
        format!(
            "AI assistance contributed to the choices or run requests for {}, with the analyst’s approval and Sandhill’s Guide templates.",
            run::listed(&assisted)
        )
    })
}

/// The report's methods paragraphs, with the two countings' paragraph after
/// the counting's own when the report has it.
fn methods_with(
    analysis: &GuidedAnalysis,
    done: &[&GuidedStep],
    compared: Option<&str>,
) -> Vec<String> {
    let mut methods = report_methods(analysis, done);
    methods.extend(assisted_method(analysis, done));
    if let Some(paragraph) = compared {
        // After the counting's own paragraph, before the later steps'.
        let at = methods
            .iter()
            .position(|method| {
                method.starts_with("Reads were") || method.starts_with("Counting the reads.")
            })
            .map_or(0, |at| at + 1);
        methods.insert(at.min(methods.len()), paragraph.to_owned());
    }
    methods
}

/// The key of [`AiMethods`] in the facts of Immunofluorescence's Report
/// step, whose page reads them.
pub(super) const AI_METHODS: &str = "ai_methods";

/// What the report's Methods say of an AI: the notebooks' sentence, which
/// comes first in the file, and the runs', which comes last.
pub(super) fn ai_methods(
    analysis: &GuidedAnalysis,
    done: &[&GuidedStep],
    notebooks: bool,
) -> AiMethods {
    AiMethods {
        notebooks: notebooks.then(|| super::guide_work::MORE_METHODS.to_owned()),
        assisted: assisted_method(analysis, done),
    }
}

/// The Methods the Report step keeps, for its page and for an agent, as the
/// report just written has them, with what an AI did in them (Juanjose,
/// 2026-12-22 for Python's single-cell Guide, 2026-12-23 for every other),
/// every step's in the report's order. None in the single-cell Guide in R,
/// whose page shows none.
fn shown_methods(
    analysis: &GuidedAnalysis,
    done: &[&GuidedStep],
    compared: Option<&str>,
    notebooks: bool,
) -> Option<String> {
    let keeps = analysis.language == GuidedLanguage::Python
        || analysis.kind.peaks()
        || matches!(
            analysis.kind,
            GuidedKind::BulkRnaseq | GuidedKind::Rtqpcr | GuidedKind::WesternBlot
        );
    if !keeps {
        return None;
    }
    let first = ai_methods(analysis, done, notebooks).notebooks.into_iter();
    let all: Vec<String> = first
        .chain(methods_with(analysis, done, compared))
        .collect();
    (!all.is_empty()).then(|| all.join("\n\n"))
}

/// Each methods paragraph with the slide title it goes under: the step it
/// came from, else what it is about.
pub(super) fn titled_methods(
    analysis: &GuidedAnalysis,
    done: &[&GuidedStep],
    compared: Option<&str>,
) -> Vec<(String, String)> {
    methods_with(analysis, done, compared)
        .into_iter()
        .map(|paragraph| {
            let from_step = done.iter().find(|step| {
                step_method(analysis.kind, step).is_some_and(|methods| methods == paragraph)
            });
            let title = match from_step {
                Some(step) => format!("Methods: {}", step.id.label_in(analysis.kind)),
                None if compared == Some(paragraph.as_str()) => {
                    "Methods: the two countings".to_owned()
                }
                None if paragraph.starts_with("The peaks were found") => {
                    "Methods: Find the peaks".to_owned()
                }
                None if paragraph.starts_with("Reads were")
                    || paragraph.starts_with("Counting the reads.") =>
                {
                    "Methods: Count the reads".to_owned()
                }
                None => "Methods".to_owned(),
            };
            (title, paragraph)
        })
        .collect()
}

/// The tools and gene sets of the reference list that `methods` names, each
/// once: the Report step's page lists them under the Methods.
pub fn cited(methods: &str) -> Vec<&'static str> {
    let mut names: Vec<_> = REFERENCES.iter().map(|(name, _)| *name).collect();
    names.dedup();
    names.retain(|name| cites(methods, name));
    names
}

fn cites(methods: &str, name: &str) -> bool {
    names_package(methods, name) || (name == "Gene Ontology" && names_package(methods, "GO"))
}

/// The references the methods ask for.
pub(super) fn references(analysis: &GuidedAnalysis, methods: &[String]) -> Vec<String> {
    let mut cited: Vec<&str> = REFERENCES
        .iter()
        .filter(|(name, _)| methods.iter().any(|method| cites(method, name)))
        .map(|(_, reference)| *reference)
        .collect();
    if analysis.kind == GuidedKind::Rtqpcr {
        cited.push("Bustin SA et al. (2025). MIQE 2.0: revision of the Minimum Information for Publication of Quantitative Real-Time PCR Experiments guidelines. *Clinical Chemistry*. <https://doi.org/10.1093/clinchem/hvaf043>.");
    }
    if analysis.kind.imaging() {
        if methods.iter().any(|m| m.contains("InstanSeg")) {
            cited.push("Goldsborough et al. (2024). Channel-invariant segmentation of cells and nuclei with InstanSeg. <https://doi.org/10.1101/2024.09.04.611150>.");
            cited.push("Aleynick et al. (2023). CPDMI training data, CC BY 4.0. <https://doi.org/10.1038/s41597-023-02108-z>.");
        }
        if methods.iter().any(|m| m.contains("SuperPlots")) {
            cited.push("Lord et al. (2020). SuperPlots. <https://doi.org/10.1083/jcb.202001064>.");
        }
    }
    if methods
        .iter()
        .any(|method| method.starts_with("Counting the reads."))
        && let Some(reference) = analysis
            .reads
            .as_ref()
            .and_then(|reads| reads.reference.as_ref())
    {
        use sandhill_proto::ReadsReferenceOrigin::*;
        cited.extend(match reference.origin {
            Gencode => Some("GENCODE (Mudge et al., 2025). *Nucleic Acids Research* 53, D966–D975. <https://doi.org/10.1093/nar/gkae1078>."),
            Ensembl { .. } => Some("Ensembl (Dyer et al., 2025). *Nucleic Acids Research* 53, D948–D957. <https://doi.org/10.1093/nar/gkae1071>."),
            Files { .. } => None,
        });
    }
    cited.into_iter().map(str::to_owned).collect()
}

pub(super) fn completed_steps(analysis: &GuidedAnalysis) -> Vec<&GuidedStep> {
    analysis
        .steps
        .iter()
        .filter(|step| {
            step.id != GuidedStepId::Report
                && matches!(step.status, GuidedStatus::Done | GuidedStatus::Warning)
                && !(analysis.kind == GuidedKind::SingleCell
                    && matches!(step.id, GuidedStepId::Compare | GuidedStepId::Pathways)
                    && step.requests.is_empty())
        })
        .collect()
}

fn report_methods(analysis: &GuidedAnalysis, done: &[&GuidedStep]) -> Vec<String> {
    let geo_download = analysis.downloaded_counts().map(|(_, download)| download);
    let geo_method = geo_download.map(|source| {
        if let Some(authors) = &source.authors {
            return author_counts_method(source, authors);
        }
        format!(
            "Raw counts were downloaded from NCBI GEO ({}, NCBI-generated RNA-seq counts, {}) on {}.",
            source.accession, source.genome, source.date
        )
    }).or_else(|| geo_tenx_method(analysis));
    let geo_symbols = geo_download.and_then(|source| {
        if let Some(package) = &analysis.geo_symbol_package {
            let ids = if source.authors.is_some() {
                "the authors' gene IDs"
            } else {
                "NCBI Gene IDs"
            };
            return Some(format!(
                "Gene symbols were mapped from {ids} using the Bioconductor package `{package}`."
            ));
        }
        if let Some(authors) = &source.authors {
            return authors
                .gene_symbols
                .then(|| "Gene symbols came from the authors' count files.".into());
        }
        let annotation = analysis
            .inputs
            .iter()
            .filter(|input| input.role == GuidedInputRole::GeneAnnotation)
            .find_map(|input| input.downloaded.as_ref())?;
        Some(format!(
            "Gene symbols came from GEO's gene annotation for {}.",
            annotation.genome
        ))
    });
    // Experiment design's paragraph first among the steps' (the plan, Q811's
    // one methods slide per step).
    let design = done
        .iter()
        .filter(|step| step.id == GuidedStepId::Design)
        .filter_map(|step| step.methods.as_deref())
        .map(str::trim)
        .filter(|text| !text.is_empty())
        // With what Read quality found against the plan, when it ran.
        .map(|text| super::design::report_paragraph(analysis, text));
    let mut methods: Vec<_> = design.chain(geo_method).chain(geo_symbols).collect();
    // RT-qPCR: the plates' paragraph, from the record.
    if analysis.kind == GuidedKind::Rtqpcr {
        methods.extend(super::qpcr::report::methods(analysis));
    }
    // A Western blot: the pictures' paragraph, from the record.
    if analysis.kind == GuidedKind::WesternBlot {
        methods.extend(super::blots::report::methods(analysis));
    }
    methods.extend(super::reads::summary::methods(analysis, done));
    if analysis.language == GuidedLanguage::Python {
        methods.extend(super::python_report::methods(done));
    } else {
        methods.extend(
            done.iter()
                // ATAC-seq's paragraph on the peaks says what Find the
                // peaks recorded, and more.
                .filter(|step| {
                    !(analysis.kind.peaks() && step.id == GuidedStepId::FindPeaks)
                        && step.id != GuidedStepId::Design
                })
                .filter_map(|step| step_method(analysis.kind, step)),
        );
        if let Some(labels) = gene_label_methods(done) {
            methods.push(labels);
        }
    }
    methods
}

fn gene_label_methods(done: &[&GuidedStep]) -> Option<String> {
    let mut significance_only = false;
    let mut volcano = false;
    let mut ma = false;
    for step in done {
        for figure in &step.figures {
            let Some(plot @ (QuickPlot::Volcano | QuickPlot::Ma)) = figure.plot else {
                continue;
            };
            let Some(QuickRequest::Plot { settings, .. }) = step
                .requests
                .iter()
                .find(|request| sandhill_proto::draws_figure(request, figure))
            else {
                continue;
            };
            if settings.regions
                || sandhill_proto::QuickFigure::drawn(plot, settings).labelled == Some(0)
            {
                continue;
            }
            match (plot, settings.label_beyond_threshold == Some(true)) {
                (QuickPlot::Volcano, true) => volcano = true,
                (QuickPlot::Ma, true) => ma = true,
                (QuickPlot::Volcano, false) => significance_only = true,
                (QuickPlot::Ma, false) if settings.label_beyond_threshold.is_some() => {
                    significance_only = true;
                }
                _ => {}
            }
        }
    }
    let mut text = Vec::new();
    let figures = match (volcano, ma) {
        (true, true) => Some("the volcano and MA plots"),
        (true, false) => Some("the volcano plots"),
        (false, true) => Some("the MA plots"),
        (false, false) => None,
    };
    if let Some(figures) = figures {
        text.push(format!("Automatic labels in {figures} were chosen by adjusted p-value, separately for higher and lower expression, among genes beyond the fold-change cutoff that passed the adjusted p-value cutoff."));
    }
    if significance_only {
        text.push("For plots drawn without the fold-change label filter, automatic labels were chosen by adjusted p-value, separately for higher and lower expression, including genes passing the adjusted p-value cutoff within the fold-change cutoff.".into());
    }
    if text.is_empty() {
        return None;
    }
    text.push("Genes chosen by name could be labelled anywhere on the plot.".into());
    Some(text.join(" "))
}

fn step_method(kind: GuidedKind, step: &GuidedStep) -> Option<String> {
    if kind == GuidedKind::Brightfield && step.id == GuidedStepId::CheckCells {
        return Some("The reader confirmed the review. Each included nucleus required a grade before scoring.".into());
    }
    let text = step.methods.as_deref()?.trim();
    if text.is_empty() {
        return None;
    }
    Some(if kind.peaks() && step.id == GuidedStepId::Pathways {
        let (one, many) = if kind == GuidedKind::ChipCut {
            ("peak", "peaks")
        } else {
            ("region", "regions")
        };
        text.replace(
            " genes without a gene symbol were left out.",
            &format!(" {many} without a gene symbol were left out."),
        )
        .replace(
            " gene without a gene symbol were left out.",
            &format!(" {one} without a gene symbol was left out."),
        )
    } else {
        text.to_owned()
    })
}

fn cell_types(step: &GuidedStep) -> impl Iterator<Item = (&str, &[serde_json::Value])> {
    step.facts["cell_types"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|cell_type| {
            let name = cell_type["cell_type"].as_str()?;
            let comparisons = cell_type["comparisons"].as_array()?;
            Some((name, comparisons.as_slice()))
        })
}

pub(super) fn heading(label: &str) -> String {
    let mut text = String::with_capacity(label.len());
    for c in label.chars() {
        match c {
            '\r' | '\n' => text.push(' '),
            '–' | '—' => text.push('-'),
            '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '#' | '$' | '&' => {
                text.push('\\');
                text.push(c);
            }
            _ => text.push(c),
        }
    }
    text
}

fn names_package(methods: &str, package: &str) -> bool {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    methods.match_indices(package).any(|(start, _)| {
        !methods[..start].ends_with(word) && !methods[start + package.len()..].starts_with(word)
    })
}

/// Which comparison each table belongs to, "GBM vs control": the results
/// tables of Find Changed Genes, then the pathway tables and results made
/// from them.
pub(super) fn comparison_of_tables(analysis: &GuidedAnalysis) -> HashMap<String, String> {
    let requests = || analysis.steps.iter().flat_map(|step| &step.requests);
    let mut of = HashMap::new();
    for request in requests() {
        if let QuickRequest::Differential { settings, .. } = request {
            for output in &settings.outputs {
                let c = &output.comparison;
                of.insert(output.name.clone(), format!("{} vs {}", c.higher, c.lower));
            }
        }
    }
    for request in requests() {
        if let QuickRequest::Enrich { table, settings } = request
            && let Some(comparison) = of.get(table).cloned()
        {
            for name in settings.tables.iter().chain([&settings.object]) {
                of.insert(name.clone(), comparison.clone());
            }
        }
    }
    of
}

#[derive(Clone)]
struct ReportLine {
    code: String,
    heatmap: bool,
}

/// A step's R lines in order, grouped under their comparison headings if
/// the step made more than one comparison.
fn step_chunks(
    requests: &[QuickRequest],
    comparisons: &HashMap<String, String>,
) -> Vec<(Option<String>, Vec<ReportLine>)> {
    let lines: Vec<_> = requests
        .iter()
        .filter_map(|request| {
            let code = run::recorded_line(request).ok()?;
            let table = match request {
                QuickRequest::Load { name, .. } | QuickRequest::LoadGeoCounts { name, .. } => {
                    Some(name)
                }
                QuickRequest::Plot { table, .. } | QuickRequest::Enrich { table, .. } => {
                    Some(table)
                }
                _ => None,
            };
            let heatmap = matches!(
                request,
                QuickRequest::Plot {
                    plot: sandhill_proto::QuickPlot::ResultsHeatmap,
                    ..
                }
            );
            Some((
                table.and_then(|t| comparisons.get(t)),
                ReportLine { code, heatmap },
            ))
        })
        .collect();
    let mut named: Vec<&String> = Vec::new();
    for comparison in lines.iter().filter_map(|(c, _)| *c) {
        if !named.contains(&comparison) {
            named.push(comparison);
        }
    }
    if named.len() < 2 {
        let all: Vec<_> = lines.into_iter().map(|(_, line)| line).collect();
        return if all.is_empty() {
            Vec::new()
        } else {
            vec![(None, all)]
        };
    }
    let of = |wanted: Option<&String>| -> Vec<_> {
        lines
            .iter()
            .filter(|(c, _)| *c == wanted)
            .map(|(_, line)| line.clone())
            .collect()
    };
    let mut chunks = vec![(None, of(None))];
    chunks.extend(named.iter().map(|c| (Some((*c).clone()), of(Some(c)))));
    chunks.retain(|(_, lines)| !lines.is_empty());
    chunks
}

/// ChIP-seq's: peaks, gained and lost (`docs/design/chip-cut-plan.md`,
/// section 10).
fn chip_explanation(id: GuidedStepId) -> Option<&'static str> {
    Some(match id {
        GuidedStepId::Samples => {
            "This step reads the merged peak counts, one row per peak of the antibody, and says which group each sample belongs to. The groups were set with the reads, before the peaks were found; the controls have no counts, each sample's peaks having been found against its own. The first group is the reference, and fold changes say how much more or less signal a peak has in another group."
        }
        GuidedStepId::Quality => {
            "Before looking for changed peaks, this step checks that the samples can be compared. The library sizes plot shows each sample's usable reads, the part counted in the merged peaks darker; a sample with far fewer reads than the others gives less reliable counts. The count distribution shows one box per sample for log2(raw count + 1) across its peaks. In the PCA plot samples with similar binding lie close together, and the correlation heatmap shows how alike each pair of samples is: samples of the same group should sit together, apart from the other groups."
        }
        GuidedStepId::NearbyGenes => {
            "Each merged peak is given the gene whose start is nearest, its distance from that start, and where it falls: at a promoter (within 3 kb of a gene start), in a UTR, exon or intron, just downstream of a gene, or between genes. Where the peaks fall says what the protein does: a factor at enhancers sits mostly in introns and between genes. A peak's nearest gene is a guess at the gene it acts on, not proof."
        }
        GuidedStepId::Changed => {
            "This step tests every merged peak for a difference in signal between the groups compared, and adjusts the p-values for testing many peaks at once. Counts are normalised by each sample's usable reads (fragments, for paired-end reads), DiffBind's default, with no spike-in. The MA plot comes first: when the treatment brings the protein to the DNA or takes it away, as androgen brings its receptor, a whole cloud of peaks lifted above or below zero can be the result itself, which normalising by the counts in the peaks would hide. In the volcano plot each dot is a peak: further right it gained signal, further left it lost signal, higher up means stronger evidence; labels are the peaks' nearest genes."
        }
        GuidedStepId::Motifs => {
            "Motifs are the short DNA words transcription factors bind. The changed peaks are split into bins by fold change, the lost peaks in two and the gained in three, and the 200 bases around each peak's summit are searched for JASPAR 2024's core vertebrate motifs. monaLisa's test, which follows HOMER's, asks which motifs are more common in a bin than in the other bins, correcting for GC content. In the heatmap a darker cell means a smaller adjusted p-value. The second figure asks another question: which motifs are more common in all peaks than in the rest of the genome, where the antibody's own protein, or its family, should come first. It reads 20,000 peaks against random stretches of the genome with the same GC content, two dots a row: the share of genome stretches with the motif (grey) and the share of peaks (black). Factors of one family bind nearly the same word, so a motif points to a family more than to one factor."
        }
        GuidedStepId::Pathways => {
            "This step asks which groups of genes, such as Gene Ontology terms or pathways, stand out among the genes nearest to changed peaks. The genes nearest to gained peaks and those nearest to lost peaks are tested apart, against every gene nearest to a tested peak. In its dot plots each row is a term: further right means a larger share of the genes is in it, a bigger dot means more genes, and a stronger colour a smaller adjusted p-value. Genes with long stretches of DNA around them collect more peaks, which the background only partly corrects."
        }
        GuidedStepId::ReadQuality => {
            "These measurements describe each sample's and each control's library by ENCODE's ChIP-seq standards: the usable reads left after nf-core's filters, the share that are not duplicates, the share of reads in the sample's peaks, and the strand cross-correlation's NSC and RSC, which say how much the reads pile up around the protein: a control's are low, as they should be. The fingerprint shows how far each sample's reads gather in a few places against its control's even spread."
        }
        _ => return None,
    })
}

/// CUT&RUN's and CUT&Tag's where they differ from ChIP-seq's (phase 4 of
/// `docs/design/chip-cut-plan.md`): fragments, IgG or none, Bowtie2 and
/// SEACR, the method's own Read quality, and own size's limit (Q976).
fn cut_explanation(id: GuidedStepId, igg: bool, spike: bool, input: bool) -> Option<&'static str> {
    Some(match id {
        // Input DNA for controls: MACS2 found the peaks (Q1229).
        GuidedStepId::Samples if input => {
            "This step reads the merged peak counts, one row per peak of the antibody, counted by Sandhill from each sample's fragments, and says which group each sample belongs to. The groups were set with the reads, before the peaks were found; the Input DNA has no counts, each sample's peaks having been found against its own with MACS2. The first group is the reference, and fold changes say how much more or less signal a peak has in another group."
        }
        GuidedStepId::ReadQuality if input => {
            "These measurements describe each sample's and each Input DNA's library by the advice of the method's authors, the makers of the kits and nf-core: the read pairs and the share Bowtie2 aligned, the share on the mitochondrial chromosome, the duplicates, the usable fragments left after nf-core's filters, the share of fragments under 120 bases, the share of fragments in the sample's MACS2 peaks and, with a spike-in, each library's reads from it. The fragment sizes show what the enzyme cut: a histone mark leaves hills at one and two nucleosomes, a transcription factor more short fragments, though CUT&RUN often carries nucleosome-sized ones around a factor."
        }
        GuidedStepId::Changed if spike => {
            "This step tests every merged peak for a difference in signal between the groups compared, and adjusts the p-values for testing many peaks at once. With E. coli DNA named in Your reads, counts are normalised by each sample's E. coli spike-in read pairs, as DiffBind does with a spike-in, so a change across the whole genome shows; Change… can compare them by usable fragments or by the counts in the peaks instead, as the methods say. The MA plot comes first: a whole cloud of peaks lifted above or below zero can be the result itself. In the volcano plot each dot is a peak: further right it gained signal, further left it lost signal, higher up means stronger evidence; labels are the peaks' nearest genes."
        }
        GuidedStepId::Samples if igg => {
            "This step reads the merged peak counts, one row per peak of the antibody, counted by Sandhill from each sample's fragments, and says which group each sample belongs to. The groups were set with the reads, before the peaks were found; the IgG have no counts, each sample's peaks having been found against its own. The first group is the reference, and fold changes say how much more or less signal a peak has in another group."
        }
        GuidedStepId::Samples => {
            "This step reads the merged peak counts, one row per peak of the antibody, counted by Sandhill from each sample's fragments, and says which group each sample belongs to. The groups were set with the reads, before the peaks were found; with no IgG, SEACR kept each sample's strongest 5% of signal as its peaks. The first group is the reference, and fold changes say how much more or less signal a peak has in another group."
        }
        GuidedStepId::Quality => {
            "Before looking for changed peaks, this step checks that the samples can be compared. The library sizes plot shows each sample's usable fragments, the part counted in the merged peaks darker; a sample with far fewer fragments than the others gives less reliable counts. The count distribution shows one box per sample for log2(raw count + 1) across its peaks. In the PCA plot samples with similar binding lie close together, and the correlation heatmap shows how alike each pair of samples is: samples of the same group should sit together, apart from the other groups."
        }
        GuidedStepId::Changed => {
            "This step tests every merged peak for a difference in signal between the groups compared, and adjusts the p-values for testing many peaks at once. Counts are normalised by each sample's usable fragments, DiffBind's default: samples are compared by their own size, so a change across the whole genome, a mark lost everywhere after a drug, doesn't show; a spike-in is what would show it. The MA plot comes first: when the treatment brings the protein to the DNA or takes it away, a whole cloud of peaks lifted above or below zero can be the result itself, which normalising by the counts in the peaks would hide. In the volcano plot each dot is a peak: further right it gained signal, further left it lost signal, higher up means stronger evidence; labels are the peaks' nearest genes."
        }
        GuidedStepId::ReadQuality if !igg => {
            "These measurements describe each sample's library by the advice of the method's authors, the makers of the kits and nf-core: the read pairs and the share Bowtie2 aligned, the share on the mitochondrial chromosome, the duplicates, the usable fragments left after nf-core's filters, the share of fragments under 120 bases, the share of fragments in the sample's peaks and, with a spike-in, each library's reads from it. The fragment sizes show what the enzyme cut: a histone mark leaves hills at one and two nucleosomes, a transcription factor more short fragments, though CUT&RUN often carries nucleosome-sized ones around a factor."
        }
        GuidedStepId::ReadQuality => {
            "These measurements describe each sample's and each IgG's library by the advice of the method's authors, the makers of the kits and nf-core: the read pairs and the share Bowtie2 aligned, the share on the mitochondrial chromosome, the duplicates, the usable fragments left after nf-core's filters, the share of fragments under 120 bases, the share of fragments in the sample's peaks and, with a spike-in, each library's reads from it. The fragment sizes show what the enzyme cut: a histone mark leaves hills at one and two nucleosomes, a transcription factor more short fragments, though CUT&RUN often carries nucleosome-sized ones around a factor."
        }
        _ => return None,
    })
}

/// The report's text for a step of this analysis: CUT&RUN's and CUT&Tag's
/// own where they differ, else its kind's.
pub(super) fn explanation_for(analysis: &GuidedAnalysis, id: GuidedStepId) -> &'static str {
    // Motifs with fewer than 10 changed compared only with the genome
    // (Q1232): no bins to explain.
    if id == GuidedStepId::Motifs
        && analysis
            .steps
            .iter()
            .find(|step| step.id == GuidedStepId::Motifs)
            .and_then(|step| step.facts["comparisons"].as_array())
            .is_some_and(|rows| {
                !rows.is_empty()
                    && rows
                        .iter()
                        .all(|row| row["genome_only"].as_bool() == Some(true))
            })
    {
        return if analysis.kind == GuidedKind::BulkAtacseq {
            "Motifs are the short DNA words transcription factors bind. Fewer than 10 regions changed, so the changed regions weren't tested in bins; instead every open region was read as the 200 bases around its summit and compared with random stretches of the genome with the same GC content, searching JASPAR 2024's core vertebrate motifs with monaLisa. The factors whose words mark the open regions come first."
        } else {
            "Motifs are the short DNA words transcription factors bind. Fewer than 10 regions changed, so the changed regions weren't tested in bins; instead every peak was read as the 200 bases around its summit and compared with random stretches of the genome with the same GC content, searching JASPAR 2024's core vertebrate motifs with monaLisa. The antibody's own protein, or its family, should come first; far down or missing, the antibody may have found little."
        };
    }
    if analysis.chip().is_some_and(|chip| chip.method.is_cut()) {
        let igg = analysis
            .reads
            .as_ref()
            .and_then(|reads| reads.atac.as_ref())
            .is_some_and(|atac| atac.assignments.iter().any(|row| row.is_control()));
        let spike = analysis
            .chip()
            .is_some_and(|chip| chip.spike_in == sandhill_proto::ChipSpikeIn::EColi);
        let input = analysis
            .reads
            .as_ref()
            .and_then(|reads| reads.atac.as_ref())
            .and_then(|atac| sandhill_proto::CutCaller::of(&atac.assignments))
            == Some(sandhill_proto::CutCaller::Macs2);
        if let Some(text) = cut_explanation(id, igg, spike, input) {
            return text;
        }
    }
    explanation(analysis.kind, analysis.language, id)
}

/// What each step is for and how to read its figures, in the report.
pub(super) fn explanation(
    kind: GuidedKind,
    language: GuidedLanguage,
    id: GuidedStepId,
) -> &'static str {
    let atac = kind == GuidedKind::BulkAtacseq;
    if kind == GuidedKind::Rtqpcr
        && let Some(text) = super::qpcr::report::explanation(id)
    {
        return text;
    }
    if kind == GuidedKind::WesternBlot
        && let Some(text) = super::blots::report::explanation(id)
    {
        return text;
    }
    if kind == GuidedKind::ChipCut
        && let Some(text) = chip_explanation(id)
    {
        return text;
    }
    match id {
        GuidedStepId::Samples if atac => {
            "This step reads the consensus region counts, one row per region where the samples' DNA was open, and says which group each sample belongs to. The groups were set with the reads, before the peaks were found; the first group is the reference, and fold changes say how much more or less open a region is in another group."
        }
        GuidedStepId::Quality if atac => {
            "Before looking for changed regions, this step checks that the samples can be compared. The library sizes plot shows each sample's usable fragments, the part counted in the consensus regions darker; a sample with far fewer fragments than the others gives less reliable counts. The count distribution shows one box per sample for log2(raw count + 1) across its regions. In the PCA plot samples with similar accessibility lie close together, and the correlation heatmap shows how alike each pair of samples is: samples of the same group should sit together, apart from the other groups."
        }
        GuidedStepId::NearbyGenes => {
            "Each consensus region is given the gene whose start is nearest, its distance from that start, and where it falls: at a promoter (within 3 kb of a gene start), in a UTR, exon or intron, just downstream of a gene, or between genes. Most of a cell's open DNA sits away from gene starts, in introns and between genes, where enhancers are. A region's nearest gene is a guess at the gene it acts on, not proof."
        }
        GuidedStepId::Changed if atac => {
            "This step tests every consensus region for a difference in accessibility between the groups compared, and adjusts the p-values for testing many regions at once. Counts are normalised by each sample's usable fragments, DiffBind's default. The MA plot comes first: most regions should sit on the zero line, and a cloud lifted above or below it means the normalising doesn't suit the study. In the volcano plot each dot is a region: further right it opened, further left it closed, higher up means stronger evidence; labels are the regions' nearest genes."
        }
        GuidedStepId::Motifs => {
            "Motifs are the short DNA words transcription factors bind. The changed regions are split into bins by fold change, the closed regions in two and the opened in three, and the 200 bases around each region's summit are searched for JASPAR 2024's core vertebrate motifs. monaLisa's test, which follows HOMER's, asks which motifs are more common in a bin than in the other bins, correcting for GC content. In the heatmap a darker cell means a smaller adjusted p-value. The second figure asks another question: which motifs are more common in all open regions than in the rest of the genome, so a factor open everywhere, changed or not, shows there and not in the heatmap. It reads 20,000 open regions against random stretches of the genome with the same GC content, two dots a row: the share of genome stretches with the motif (grey) and the share of open regions (black). Factors of one family bind nearly the same word, so a motif points to a family more than to one factor."
        }
        GuidedStepId::Pathways if atac => {
            "This step asks which groups of genes, such as Gene Ontology terms or pathways, stand out among the genes nearest to changed regions. The genes nearest to opened regions and those nearest to closed regions are tested apart, against every gene nearest to a tested region. In its dot plots each row is a term: further right means a larger share of the genes is in it, a bigger dot means more genes, and a stronger colour a smaller adjusted p-value. Genes with long stretches of DNA around them collect more regions, which the background only partly corrects."
        }
        GuidedStepId::Samples if kind == GuidedKind::SingleCell => {
            "Each filtered Cell Ranger matrix is one sample. It records how many molecules of each gene were counted in each cell. The gene names can sometimes indicate the organism, and the sample sheet can name the condition each sample came from."
        }
        GuidedStepId::Quality if language == GuidedLanguage::Python => {
            "OmicVerse checks each cell's counts, detected genes and mitochondrial share, and can find doublets: two cells caught in one droplet. The violins also show hemoglobin and ribosomal percentages. A cell can fail more than one check."
        }
        GuidedStepId::Quality if kind == GuidedKind::SingleCell => {
            "scop finds cells far from each sample's usual counts and genes, cells with a high share of mitochondrial reads, and doublets: two cells caught in one droplet. The violins also show hemoglobin and cytosolic ribosomal percentages. Only the cutoffs in use are drawn. The summary shows why cells were left out; a cell can fail more than one check."
        }
        GuidedStepId::Samples if kind == GuidedKind::Brightfield => {
            "Each patient contributes one value per measure and region. Counts are pooled across the patient's fields before scoring."
        }
        GuidedStepId::Samples if kind == GuidedKind::Immunofluorescence => {
            "This step says what one sample is (a person, an animal, an independent experiment) and which group each belongs to; the first group is the one that the others are compared with. The tests use one value for each sample, never its images or its cells."
        }
        GuidedStepId::Samples => {
            "This step reads the count table and says which group each sample belongs to. The groups are what the analysis compares: the first group of each factor is the reference, and fold changes say how much higher or lower a gene is in another group than in the reference."
        }
        GuidedStepId::Quality => {
            "Before looking for changed genes, this step checks that the samples can be compared. The library sizes plot shows how many reads were counted for each sample; a sample with far fewer reads than the others gives less reliable counts. The count distribution shows one box per sample for log2(raw count + 1) across its genes. In the PCA plot samples with similar expression lie close together, and the correlation heatmap shows how alike each pair of samples is, redder for more alike: samples of the same group should sit together, apart from the other groups."
        }
        GuidedStepId::Normalise => {
            "The raw counts and log-normalised expression retain every kept gene. The variance plots show which genes and PCA dimensions contribute to clustering."
        }
        GuidedStepId::Changed => {
            "This step tests every gene for a difference in expression between the groups compared, and adjusts the p-values for testing thousands of genes at once. In the volcano plot each dot is a gene: further from the middle means a larger fold change, higher up means stronger evidence, and the coloured genes pass the cutoffs. The MA plot shows each gene's fold change against its average expression, so you can see whether the changes rest on genes with few reads."
        }
        GuidedStepId::Compare => {
            "Each sample's cells of a cell type are added up, so each sample counts once. The test compares samples, not cells, because cells from one person are not independent."
        }
        GuidedStepId::Pathways if kind == GuidedKind::SingleCell => {
            "For each compared cell type, this step either tests which pathways stand out among genes higher or lower in expression, or ranks all tested genes for gene set enrichment analysis (GSEA). These are changes within each cell type, not differences in the share of cells of that type."
        }
        GuidedStepId::Pathways => {
            "This step asks which groups of genes, such as Gene Ontology terms or pathways, stand out among the changed genes. Over-representation analysis, the default, tests the genes higher and the genes lower apart: does either list hold more genes of a gene set than chance would give, against all the genes tested? In its dot plots each row is a term: further right means a larger share of the changed genes belongs to it, a bigger dot means more genes, and a stronger colour a smaller adjusted p-value. GSEA instead ranks every tested gene, from most clearly higher to most clearly lower, and asks whether a gene set's genes gather at either end, so it needs no cutoff for changed genes. A positive normalized enrichment score (NES) means a gene set's genes tend to be higher, a negative one lower."
        }
        GuidedStepId::Clusters if language == GuidedLanguage::Python => {
            "Leiden groups cells with similar gene expression. Each dot on the UMAP is one cell. The sample and cell-cycle views show how those labels line up with the clusters. When the resolution was chosen automatically, the curve shows how stable the groups were on the real and shuffled data."
        }
        GuidedStepId::Clusters => {
            "This step groups cells with similar gene expression. The elbow plot shows how much variation each PCA dimension captures and marks the last dimension used. Each dot on the UMAP is a cell. Nearby cells tend to have similar expression, but distances between whole clusters need not be meaningful. Colours by sample or condition help you see where the groups mix."
        }
        GuidedStepId::Markers => {
            "Marker genes are more highly expressed in a cluster than in other cells. The top markers help describe the clusters; they are not evidence of differences between conditions."
        }
        GuidedStepId::Names => {
            "The names are the user's interpretations of the clusters from their marker genes, not verified cell identities. A cluster can remain Unknown when the evidence is weak."
        }
        GuidedStepId::ReadQuality if atac => {
            "These measurements describe each sample's library by ENCODE's ATAC-seq standards: the usable fragments left after nf-core's filters, the share of reads on the mitochondrial chromosome, the share that are not duplicates, the fragment sizes (open DNA under 100 bases, one nucleosome around 200), TSS enrichment (the signal at gene starts against their surroundings) and FRiP (the share of fragments in the consensus regions)."
        }
        GuidedStepId::ReadQuality => {
            "These measurements describe how each sample's reads were trimmed and counted. The share counted uses the trimmed reads. The ribosomal and mitochondrial shares use the unrounded counts Salmon assigned to transcripts. Duplication is estimated within each lane and averaged by read depth. High duplication alone is common in highly expressed RNA."
        }
        GuidedStepId::Design => {
            "Sandhill suggested how to prepare the samples and what to ask the sequencing facility for, from the answers given about the samples and the aim, each suggestion with its reason and a published source; the facility's own advice comes first. The answers, each suggestion with its source, and the request for the facility are in the design folder."
        }
        GuidedStepId::Reads
        | GuidedStepId::CountReads
        | GuidedStepId::FindPeaks
        | GuidedStepId::Images
        | GuidedStepId::Channels
        | GuidedStepId::ImageQuality
        | GuidedStepId::FindCells
        | GuidedStepId::CheckCells
        | GuidedStepId::PositiveCells
        | GuidedStepId::PositiveAreas
        | GuidedStepId::CompareGroups
        | GuidedStepId::Report
        | GuidedStepId::Plates
        | GuidedStepId::Targets
        | GuidedStepId::WellChecks
        | GuidedStepId::ReferenceGenes
        | GuidedStepId::Blots
        | GuidedStepId::Lanes
        | GuidedStepId::Bands
        | GuidedStepId::Experiments => "",
    }
}

/// The packages and gene set sources the report cites when the methods
/// name them, from R's `citation()` or the project's citation guidance.
const REFERENCES: &[(&str, &str)] = &[
    // RT-qPCR (western-qpcr-plan, section 23).
    (
        "Livak",
        "Livak KJ and Schmittgen TD (2001). Analysis of relative gene expression data using real-time quantitative PCR and the 2^−ΔΔCT method. *Methods* 25, 402–408. <https://doi.org/10.1006/meth.2001.1262>.",
    ),
    (
        "Vandesompele",
        "Vandesompele J et al. (2002). Accurate normalization of real-time quantitative RT-PCR data by geometric averaging of multiple internal control genes. *Genome Biology* 3, research0034. <https://doi.org/10.1186/gb-2002-3-7-research0034>.",
    ),
    (
        "emmeans",
        "Lenth RV. *emmeans: Estimated Marginal Means, aka Least-Squares Means*. R package. <https://doi.org/10.32614/CRAN.package.emmeans>.",
    ),
    (
        "fastp",
        "fastp (2018). *Bioinformatics* 34, i884–i890. <https://doi.org/10.1093/bioinformatics/bty560>.",
    ),
    (
        "Salmon",
        "Salmon (2017). *Nature Methods* 14, 417–419. <https://doi.org/10.1038/nmeth.4197>.",
    ),
    (
        "tximport",
        "tximport (2015). *F1000Research* 4, 1521. <https://doi.org/10.12688/f1000research.7563.2>.",
    ),
    (
        "MultiQC",
        "MultiQC (2016). *Bioinformatics* 32, 3047–3048. <https://doi.org/10.1093/bioinformatics/btw354>.",
    ),
    (
        "OmicVerse",
        "Zeng et al. (2024). OmicVerse. *Nature Communications* 15, 5983. <https://doi.org/10.1038/s41467-024-50194-3>.",
    ),
    (
        "PyDESeq2",
        "Muzellec et al. (2023). PyDESeq2. *Bioinformatics* 39, btad547. <https://doi.org/10.1093/bioinformatics/btad547>.",
    ),
    (
        "Leiden",
        "Traag et al. (2019). From Louvain to Leiden. *Scientific Reports* 9, 5233. <https://doi.org/10.1038/s41598-019-41695-z>.",
    ),
    (
        "Harmony",
        "Korsunsky et al. (2019). Harmony. *Nature Methods* 16, 1289–1296. <https://doi.org/10.1038/s41592-019-0619-0>.",
    ),
    (
        "SCSA",
        "Cao et al. (2020). SCSA. *Frontiers in Genetics* 11, 490. <https://doi.org/10.3389/fgene.2020.00490>.",
    ),
    (
        "pyscdblfinder",
        "pyscdblfinder, the Python implementation of scDblFinder. <https://pypi.org/project/pyscdblfinder/>.",
    ),
    (
        "scCODA model",
        "Büttner et al. (2021). scCODA. *Nature Communications* 12, 6876. <https://doi.org/10.1038/s41467-021-27150-6>.",
    ),
    (
        "Enrichr",
        "Kuleshov et al. (2016). Enrichr. *Nucleic Acids Research* 44, W90–W97. <https://doi.org/10.1093/nar/gkw377>.",
    ),
    (
        "scop",
        "Meng X, Zhu H, Li Y and Zhang H (2026). *scop: Single-cell and Spatial omics analysis pipeline*. R package 0.9.2, commit `b889fd7c43324cfe0037bb31b23a9957ebf1abbc`. <https://github.com/mengxu98/scop>.",
    ),
    (
        "scDblFinder",
        "Germain P-L, Lun A, Garcia Meixide C, Macnair W and Robinson MD (2022). Doublet identification in single-cell sequencing data using scDblFinder. *F1000Research*. <https://doi.org/10.12688/f1000research.73600.2>.",
    ),
    (
        "speckle",
        "Phipson B, Sim CB, Porrello ER, Hewitt AW, Powell J and Oshlack A (2022). propeller: testing for differences in cell type proportions in single cell data. *Bioinformatics* 38(20):4720-4726. <https://doi.org/10.1093/bioinformatics/btac582>.",
    ),
    (
        "GOSemSim",
        "Yu G et al. (2010). GOSemSim: an R package for measuring semantic similarity among GO terms and gene products. *Bioinformatics* 26(7):976-978.",
    ),
    (
        "Crowell",
        "Crowell HL, Soneson C, Germain P-L et al. (2020). muscat detects subpopulation-specific state transitions from multi-sample multi-condition single-cell transcriptomics data. *Nature Communications* 11, 6077. <https://doi.org/10.1038/s41467-020-19894-4>.",
    ),
    (
        "Seurat",
        "Hao Y et al. (2023). Dictionary learning for integrative, multimodal and scalable single-cell analysis. *Nature Biotechnology*. <https://doi.org/10.1038/s41587-023-01767-y>.",
    ),
    (
        "harmony",
        "Patikas N et al. (2026). *harmony: Fast, Sensitive, and Accurate Integration of Single Cell Data*. R package. <https://doi.org/10.32614/CRAN.package.harmony>.",
    ),
    (
        "presto",
        "Korsunsky I, Nathan A, Millard N and Raychaudhuri S (2024). *presto: Fast Functions for Differential Expression using Wilcox and AUC*. R package.",
    ),
    (
        "DESeq2",
        "Love MI, Huber W and Anders S (2014). Moderated estimation of fold change and dispersion for RNA-seq data with DESeq2. *Genome Biology* 15:550.",
    ),
    (
        "edgeR",
        "Chen Y et al. (2025). edgeR v4: powerful differential analysis of sequencing data with expanded functionality and improved support for small counts and larger datasets. *Nucleic Acids Research* 53:gkaf018.",
    ),
    (
        "limma",
        "Ritchie ME et al. (2015). limma powers differential expression analyses for RNA-sequencing and microarray studies. *Nucleic Acids Research* 43:e47.",
    ),
    // citation("PubOmixR") credits Juanjose.
    (
        "PubOmixR",
        "Juanjose (2026). PubOmixR: Publication-Quality Omics Visualization and Enrichment Analysis. R package, https://github.com/vascbio/PubOmixR.",
    ),
    (
        "clusterProfiler",
        "Wu T et al. (2021). clusterProfiler 4.0: a universal enrichment tool for interpreting omics data. *The Innovation* 2:100141.",
    ),
    // citation("fgsea").
    (
        "fgsea",
        "Korotkevich G, Sukhov V and Sergushichev A (2019). Fast gene set enrichment analysis. *bioRxiv* doi:10.1101/060012.",
    ),
    // https://biit.cs.ut.ee/gprofiler/page/citing, then citation("gprofiler2").
    (
        "g:Profiler",
        "Kolberg L, Raudvere U, Kuzmin I, Adler P, Vilo J and Peterson H (2023). g:Profiler: interoperable web service for functional enrichment analysis and gene identifier mapping (2023 update). *Nucleic Acids Research* doi:10.1093/nar/gkad347.",
    ),
    (
        "g:Profiler",
        "Kolberg L, Raudvere U, Kuzmin I, Vilo J and Peterson H (2020). gprofiler2: an R package for gene list functional enrichment analysis and namespace conversion toolset g:Profiler. *F1000Research* 9 (ELIXIR):709.",
    ),
    // https://geneontology.org/docs/go-citation-policy/
    (
        "Gene Ontology",
        "Ashburner et al. (2000). Gene ontology: tool for the unification of biology. *Nature Genetics* 25(1):25-9. doi:10.1038/75556.",
    ),
    (
        "Gene Ontology",
        "The Gene Ontology Consortium (2025). The Gene Ontology knowledgebase in 2026. *Nucleic Acids Research* gkaf1292. doi:10.1093/nar/gkaf1292.",
    ),
    // https://www.kegg.jp/kegg/kegg1.html
    (
        "KEGG",
        "Kanehisa M, Furumichi M, Sato Y, Matsuura Y and Ishiguro-Watanabe M (2027). KEGG for characterizing genomes and pathways in the biosphere. *Nucleic Acids Research* 55:gkag1042. doi:10.1093/nar/gkag1042.",
    ),
    (
        "KEGG",
        "Kanehisa M and Goto S (2000). KEGG: Kyoto Encyclopedia of Genes and Genomes. *Nucleic Acids Research* 28:27-30.",
    ),
    // https://reactome.org/cite
    (
        "Reactome",
        "Ragueneau E et al. (2025). The Reactome Knowledgebase 2026. *Nucleic Acids Research* doi:10.1093/nar/gkaf1223.",
    ),
    // https://www.wikipathways.org/cite.html
    (
        "WikiPathways",
        "Agrawal A et al. (2024). WikiPathways 2024: next generation pathway database. *Nucleic Acids Research* doi:10.1093/nar/gkad960.",
    ),
    // https://www.gsea-msigdb.org/gsea/msigdb/index.jsp, the papers' own
    // titles and pages from their DOIs.
    (
        "MSigDB",
        "Subramanian A, Tamayo P et al. (2005). Gene set enrichment analysis: a knowledge-based approach for interpreting genome-wide expression profiles. *PNAS* 102(43):15545-15550.",
    ),
    (
        "MSigDB",
        "Liberzon A et al. (2011). Molecular signatures database (MSigDB) 3.0. *Bioinformatics* 27(12):1739-1740.",
    ),
];

pub(super) fn record_lock(project: &Path) -> Result<fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    let dir = project.join(".sandhill");
    anyhow::ensure!(
        dir.symlink_metadata()?.is_dir(),
        "The analysis record folder has moved."
    );
    let lock = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(dir.join(".analysis-record.lock"))?;
    lock.lock().context("cannot lock the analysis record")?;
    // A daemon that ended as it put a step's results in place left the rest
    // to whoever comes next.
    staged::recover(project)?;
    Ok(lock)
}

pub(super) fn save_record(project: &Path, analysis: &GuidedAnalysis) -> Result<()> {
    sandhill_proto::rule!(
        "every change to analysis.json holds its lock",
        record_locked(project),
        "{}",
        project.display()
    );
    // A step that has run again is out of date for no reason of before.
    let settled = |step: &GuidedStep| step.why.is_some() && step.status != GuidedStatus::OutOfDate;
    let mut analysis = std::borrow::Cow::Borrowed(analysis);
    if analysis.steps.iter().any(settled) {
        for step in analysis.to_mut().steps.iter_mut().filter(|s| settled(s)) {
            step.why = None;
        }
    }
    write_atomic(
        &project.join(GUIDED_RECORD),
        &serde_json::to_vec_pretty(&*analysis)?,
    )
    .context("cannot save the analysis")
}

/// Whether the analysis record's lock is held: another open of its lock
/// file can't take it, as locks conflict between open files even within
/// one process. For the runtime check in [`save_record`].
fn record_locked(project: &Path) -> bool {
    let Ok(file) = fs::File::open(project.join(".sandhill/.analysis-record.lock")) else {
        return false;
    };
    match file.try_lock() {
        Ok(()) => {
            let _ = file.unlock();
            false
        }
        Err(_) => true,
    }
}

pub(super) fn file_sha256(path: &Path) -> Result<String> {
    let mut hash = Sha256::new();
    super::hash_file(&mut hash, path)?;
    Ok(hex(&hash.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sandhill_proto::{
        GeneIds, GuidedAuthorFile, GuidedAuthorMatch, GuidedCheck, GuidedLeftOut, QuickComparison,
        QuickCutoffs, QuickDeBatch, QuickDeContrast, QuickDeDesign, QuickDeMethod, QuickDeOutput,
        QuickDeSettings, QuickEnrichChoices, QuickEnrichMethod, QuickEnrichSettings, QuickGeneSets,
        QuickPlot, QuickSettings, QuickValues,
    };
    use std::os::unix::fs::PermissionsExt;

    fn inputs(dir: &Path) -> (String, String) {
        let counts = dir.join("counts.csv");
        fs::write(&counts, "gene,a_1,a_2,b_1,b_2\nENSG00000000003,1,2,3,4\n").unwrap();
        let sheet = dir.join("samples.tsv");
        fs::write(&sheet, "sample\tgroup\na_1\ta\n").unwrap();
        (
            counts.to_string_lossy().into_owned(),
            sheet.to_string_lossy().into_owned(),
        )
    }

    fn made(dir: &Path) -> PathBuf {
        let (counts, sheet) = inputs(dir);
        create(
            GuidedKind::BulkRnaseq,
            GuidedLanguage::R,
            &dir.to_string_lossy(),
            "Treated vs control",
            &[counts],
            Some(&sheet),
        )
        .unwrap()
    }

    #[test]
    fn a_new_analysis_has_its_inputs_card_and_steps() {
        let dir = tempfile::tempdir().unwrap();
        let counts = dir.path().join("counts.csv");
        let sheet = dir.path().join("samples.tsv");
        let project = made(dir.path());
        assert_eq!(
            project,
            fs::canonicalize(dir.path().join("Treated vs control")).unwrap()
        );
        let counts = counts.canonicalize().unwrap();
        let sheet = sheet.canonicalize().unwrap();
        assert_eq!(
            fs::read_link(project.join("data/counts.csv")).unwrap(),
            counts
        );
        assert_eq!(
            fs::read(project.join("data/counts.csv")).unwrap(),
            fs::read(&counts).unwrap()
        );
        assert_eq!(
            fs::read_link(project.join("data/samples.tsv")).unwrap(),
            sheet
        );
        assert!(project.join("results").is_dir());

        let card = folder::card(&project).unwrap();
        assert!(!card.scratch);
        assert!(card.tables.is_empty());
        assert_eq!(
            card.sources,
            [counts.to_str().unwrap(), sheet.to_str().unwrap()]
        );

        let analysis = read(&project).unwrap();
        assert_eq!(analysis.version, 1);
        assert_eq!(analysis.kind, GuidedKind::BulkRnaseq);
        assert_eq!(analysis.name, "Treated vs control");
        assert_eq!(analysis.inputs.len(), 2);
        let first = &analysis.inputs[0];
        assert_eq!(first.role, GuidedInputRole::Counts);
        assert_eq!(first.file, "data/counts.csv");
        assert_eq!(first.source, counts.to_str().unwrap());
        assert_eq!(
            first.sha256,
            hex(&Sha256::digest(fs::read(&counts).unwrap()))
        );
        assert_eq!(analysis.inputs[1].role, GuidedInputRole::SampleSheet);
        assert_eq!(analysis.inputs[1].file, "data/samples.tsv");
        assert_eq!(analysis.inputs[1].sha256, file_sha256(&sheet).unwrap());
        assert_eq!(
            inputs_status(&project).unwrap(),
            GuidedInputsStatus {
                linked: true,
                missing: Vec::new()
            }
        );
        let ids: Vec<_> = analysis.steps.iter().map(|s| s.id).collect();
        // Experiment design first, skipped: made from a count table (Q844).
        assert_eq!(ids[0], GuidedStepId::Design);
        assert_eq!(ids[1..], *GuidedKind::BulkRnaseq.steps());
        assert!(analysis.design.as_ref().is_some_and(|d| d.skipped()));
        assert!(
            analysis
                .steps
                .iter()
                .all(|s| s.status == GuidedStatus::NotRun)
        );
        assert!(analysis.report_file.is_none());
    }

    #[test]
    fn locate_accepts_only_the_original_data_and_remembers_the_new_location() {
        let dir = tempfile::tempdir().unwrap();
        let project = made(dir.path());
        let file = "data/counts.csv";
        let link = project.join(file);
        let original = fs::read_link(&link).unwrap();
        let moved = dir.path().join("renamed counts.csv");
        fs::rename(&original, &moved).unwrap();
        let missing = inputs_status(&project).unwrap();
        assert!(missing.linked);
        assert_eq!(
            missing.missing,
            [GuidedMissingInput {
                file: file.into(),
                role: GuidedInputRole::Counts,
                source: original.to_str().unwrap().into(),
                sample: None,
                directory: false,
            }]
        );
        let wrong = dir.path().join("different.csv");
        fs::write(&wrong, "not the original").unwrap();
        assert_eq!(
            locate(&project, file, wrong.to_str().unwrap())
                .unwrap_err()
                .to_string(),
            "This isn't the same file the analysis started with."
        );
        assert_eq!(fs::read_link(&link).unwrap(), original);
        assert_eq!(inputs_status(&project).unwrap(), missing);

        let status = locate(&project, file, moved.to_str().unwrap()).unwrap();
        let moved = moved.canonicalize().unwrap();
        assert!(status.linked && status.missing.is_empty());
        assert_eq!(fs::read_link(&link).unwrap(), moved);
        assert_eq!(
            read(&project).unwrap().inputs[0].source,
            original.to_str().unwrap()
        );
        fs::remove_file(&moved).unwrap();
        assert_eq!(
            inputs_status(&project).unwrap().missing[0].source,
            moved.to_str().unwrap()
        );
    }

    #[test]
    fn old_analyses_keep_their_copies() {
        let dir = tempfile::tempdir().unwrap();
        let project = made(dir.path());
        let analysis = read(&project).unwrap();
        for input in &analysis.inputs {
            let at = project.join(&input.file);
            fs::remove_file(&at).unwrap();
            fs::copy(&input.source, at).unwrap();
        }
        assert_eq!(
            inputs_status(&project).unwrap(),
            GuidedInputsStatus::default()
        );
        let input = &analysis.inputs[0];
        assert_eq!(
            locate(&project, &input.file, &input.source)
                .unwrap_err()
                .to_string(),
            "That input isn't a link."
        );
        assert!(
            fs::symlink_metadata(project.join(&input.file))
                .unwrap()
                .is_file()
        );
    }

    #[test]
    fn a_taken_name_an_unwritable_folder_and_two_inputs_of_one_name_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let (counts, sheet) = inputs(dir.path());
        let parent = dir.path().to_string_lossy().into_owned();
        made(dir.path());
        let taken = create(
            GuidedKind::BulkRnaseq,
            GuidedLanguage::R,
            &parent,
            "Treated vs control",
            std::slice::from_ref(&counts),
            None,
        )
        .unwrap_err();
        assert!(taken.to_string().contains("already there"), "{taken:#}");
        assert!(
            create(
                GuidedKind::BulkRnaseq,
                GuidedLanguage::R,
                &parent,
                "../up",
                std::slice::from_ref(&counts),
                None
            )
            .is_err(),
            "a name is one folder"
        );

        let locked = dir.path().join("locked");
        fs::create_dir(&locked).unwrap();
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o555)).unwrap();
        let unwritable = create(
            GuidedKind::BulkRnaseq,
            GuidedLanguage::R,
            &locked.to_string_lossy(),
            "Mine",
            std::slice::from_ref(&counts),
            Some(&sheet),
        )
        .unwrap_err();
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(
            unwritable.to_string().contains("can't write"),
            "{unwritable:#}"
        );

        let other = dir.path().join("other");
        fs::create_dir(&other).unwrap();
        let same = other.join("Counts.CSV");
        fs::write(&same, "sample,group\n").unwrap();
        let twice = create(
            GuidedKind::BulkRnaseq,
            GuidedLanguage::R,
            &parent,
            "Twice",
            &[counts],
            Some(&same.to_string_lossy()),
        )
        .unwrap_err();
        assert!(twice.to_string().contains("same file name"), "{twice:#}");
        assert!(
            !dir.path().join("Twice").exists(),
            "nothing is made when refused"
        );
    }

    fn matrix(dir: &Path, files: [&str; 3]) -> String {
        fs::create_dir_all(dir).unwrap();
        for file in files {
            fs::write(dir.join(file), file.as_bytes()).unwrap();
        }
        dir.to_string_lossy().into_owned()
    }

    #[test]
    fn single_cell_links_the_filtered_matrices_and_names_the_samples() {
        let dir = tempfile::tempdir().unwrap();
        let parent = dir.path();
        let source = parent.join("sources");
        let outs = source.join("A/Treated #1/outs");
        let h5 = outs.join("filtered_feature_bc_matrix.h5");
        let plain = ["barcodes.tsv", "features.tsv", "matrix.mtx"];
        let gzip = ["barcodes.tsv.gz", "features.tsv.gz", "matrix.mtx.gz"];
        let v2 = ["barcodes.tsv", "genes.tsv", "matrix.mtx"];
        matrix(&outs.join("filtered_feature_bc_matrix"), gzip);
        fs::write(&h5, "counts").unwrap();
        fs::write(outs.join("possorted_genome_bam.bam"), "not linked").unwrap();
        let h5_direct = source.join("donor.h5");
        fs::write(&h5_direct, "other counts").unwrap();
        let folder = matrix(&source.join("B/Treated #1/selected matrix"), plain);
        let run = source.join("Controls");
        let run_matrix = matrix(&run.join("outs/filtered_feature_bc_matrix"), gzip);
        fs::write(Path::new(&run_matrix).join("unrelated.bam"), "not hashed").unwrap();
        let pbmc = source.join("pbmc3k/filtered_gene_bc_matrices");
        let genome = matrix(&pbmc.join("hg19"), v2);
        let (_, sheet) = inputs(parent);
        let strings = [
            h5_direct.to_string_lossy().into_owned(),
            outs.to_string_lossy().into_owned(),
            folder,
            run.to_string_lossy().into_owned(),
            genome.clone(),
            pbmc.to_string_lossy().into_owned(),
        ];
        let project = create(
            GuidedKind::SingleCell,
            GuidedLanguage::R,
            &parent.to_string_lossy(),
            "Single cells",
            &strings,
            Some(&sheet),
        )
        .unwrap();
        let record = read(&project).unwrap();
        assert_eq!(record.kind, GuidedKind::SingleCell);
        assert!(
            record
                .steps
                .iter()
                .map(|s| s.id)
                .eq(GuidedKind::SingleCell.steps().iter().copied())
        );
        let expected = [
            (
                "sources",
                "filtered_feature_bc_matrix.h5",
                strings[0].as_str(),
            ),
            (
                "Treated__1",
                "filtered_feature_bc_matrix.h5",
                h5.to_str().unwrap(),
            ),
            (
                "Treated__1_2",
                "filtered_feature_bc_matrix",
                strings[2].as_str(),
            ),
            (
                "Controls",
                "filtered_feature_bc_matrix",
                run_matrix.as_str(),
            ),
            ("pbmc3k", "filtered_feature_bc_matrix", genome.as_str()),
            ("pbmc3k_2", "filtered_feature_bc_matrix", genome.as_str()),
        ];
        for (input, (sample, basename, source)) in record.inputs.iter().zip(expected) {
            assert_eq!(input.role, GuidedInputRole::CellRanger);
            assert_eq!(input.sample.as_deref(), Some(sample));
            let source = Path::new(source).canonicalize().unwrap();
            assert_eq!(input.source, source.to_str().unwrap());
            assert_eq!(input.file, format!("data/{sample}/{basename}"));
            let at = project.join(&input.file);
            assert_eq!(fs::read_link(&at).unwrap(), source);
            assert_eq!(fs::read_dir(at.parent().unwrap()).unwrap().count(), 1);
            if at.is_dir() {
                let files = match sample {
                    "Treated__1_2" => plain,
                    "Controls" => gzip,
                    _ => v2,
                };
                let mut sha = Sha256::new();
                for file in files {
                    let bytes = fs::read(source.join(file)).unwrap();
                    assert_eq!(bytes, fs::read(at.join(file)).unwrap());
                    sha.update(file.as_bytes());
                    sha.update(bytes);
                }
                assert_eq!(input.sha256, hex(&sha.finalize()));
            } else {
                assert_eq!(fs::read(&at).unwrap(), fs::read(&source).unwrap());
                assert_eq!(input.sha256, file_sha256(&source).unwrap());
            }
        }
        assert_eq!(record.inputs.len(), expected.len() + 1);
        let sheet = record.inputs.last().unwrap();
        assert_eq!(sheet.role, GuidedInputRole::SampleSheet);
        assert_eq!(sheet.file, "data/samples.tsv");
        assert_eq!(
            fs::read_link(project.join(&sheet.file)).unwrap(),
            Path::new(&sheet.source)
        );
        assert!(folder::card(&project).unwrap().tables.is_empty());
    }

    #[test]
    fn locate_a_matrix_folder_checks_its_three_files() {
        let dir = tempfile::tempdir().unwrap();
        let files = ["barcodes.tsv", "features.tsv", "matrix.mtx"];
        let source = matrix(&dir.path().join("raw/sample"), files);
        let project = create(
            GuidedKind::SingleCell,
            GuidedLanguage::R,
            dir.path().to_str().unwrap(),
            "Project",
            &[source],
            None,
        )
        .unwrap();
        let record = read(&project).unwrap();
        let input = &record.inputs[0];
        let moved = dir.path().join("moved");
        fs::rename(&input.source, &moved).unwrap();
        let missing = inputs_status(&project).unwrap().missing;
        assert_eq!(missing.len(), 1);
        assert!(missing[0].directory);
        assert_eq!(missing[0].source, input.source);

        let wrong = matrix(&dir.path().join("different"), files);
        fs::write(Path::new(&wrong).join("matrix.mtx"), "changed").unwrap();
        assert_eq!(
            locate(&project, &input.file, &wrong)
                .unwrap_err()
                .to_string(),
            "This isn't the same file the analysis started with."
        );
        assert_eq!(
            fs::read_link(project.join(&input.file)).unwrap(),
            Path::new(&input.source)
        );
        let status = locate(&project, &input.file, moved.to_str().unwrap()).unwrap();
        assert!(status.linked && status.missing.is_empty());
        assert_eq!(
            fs::read_link(project.join(&input.file)).unwrap(),
            moved.canonicalize().unwrap()
        );
    }

    #[test]
    fn bulk_requires_one_count_table_and_single_cell_refuses_unfiltered_or_ambiguous_inputs() {
        let dir = tempfile::tempdir().unwrap();
        let parent = dir.path().to_string_lossy();
        let (counts, sheet) = inputs(dir.path());
        for choices in [vec![], vec![counts, sheet]] {
            let err = create(
                GuidedKind::BulkRnaseq,
                GuidedLanguage::R,
                &parent,
                "No project",
                &choices,
                None,
            )
            .unwrap_err();
            assert!(
                err.to_string().contains("exactly one count table"),
                "{err:#}"
            );
        }
        let raw = dir.path().join("run/outs/raw_feature_bc_matrix.h5");
        let raw_v2 = dir.path().join("raw_gene_bc_matrices/hg19");
        let v2 = ["barcodes.tsv", "genes.tsv", "matrix.mtx"];
        matrix(&raw_v2, v2);
        fs::create_dir_all(raw.parent().unwrap()).unwrap();
        fs::write(&raw, "raw counts").unwrap();
        for path in [&raw, &raw_v2, &dir.path().join("run")] {
            let err = create(
                GuidedKind::SingleCell,
                GuidedLanguage::R,
                &parent,
                "No project",
                &[path.to_string_lossy().into()],
                None,
            )
            .unwrap_err();
            assert_eq!(
                err.to_string(),
                "This is the raw matrix, with empty droplets. Choose filtered_feature_bc_matrix."
            );
        }
        let genomes = dir.path().join("genomes");
        matrix(&genomes.join("hg19"), v2);
        matrix(&genomes.join("mm10"), v2);
        let err = create(
            GuidedKind::SingleCell,
            GuidedLanguage::R,
            &parent,
            "No project",
            &[genomes.to_string_lossy().into()],
            None,
        )
        .unwrap_err();
        assert!(
            err.to_string()
                .contains("Choose the filtered matrix for one genome.")
        );
        let err = create(
            GuidedKind::SingleCell,
            GuidedLanguage::R,
            &parent,
            "No project",
            &["missing".into()],
            None,
        )
        .unwrap_err();
        assert!(err.to_string().contains("Choose a filtered Cell Ranger"));
        assert!(!dir.path().join("No project").exists());
    }

    /// The bench Guides' reports tell of no count table and no genes: the
    /// images' "Your samples" had the RNA-seq one's text (Q1848).
    #[test]
    fn a_bench_report_never_speaks_of_a_count_table() {
        for kind in [
            GuidedKind::Immunofluorescence,
            GuidedKind::Rtqpcr,
            GuidedKind::WesternBlot,
        ] {
            let said = explanation(kind, GuidedLanguage::R, GuidedStepId::Samples);
            assert!(said.contains("what one sample is"), "{kind:?}: {said}");
            for id in kind.steps().iter().copied() {
                let said = explanation(kind, GuidedLanguage::R, id);
                assert!(!said.contains("count table"), "{kind:?} {id:?}: {said}");
            }
        }
    }

    #[test]
    fn single_cell_report_explains_its_steps_and_cites_only_the_methods_used() {
        let mut analysis = worked();
        analysis.kind = GuidedKind::SingleCell;
        analysis.steps = analysis
            .kind
            .steps()
            .iter()
            .map(|&id| {
                let mut step = GuidedStep::new(id);
                step.status = GuidedStatus::Done;
                step
            })
            .collect();
        analysis.steps[1].methods = Some("SeuratObject implements the assay.".into());
        analysis.steps[2].methods = Some("Seurat normalized RNA counts.".into());
        analysis.steps[3].methods = Some("Wilcoxon from Seurat.".into());
        analysis.steps[4].requests = vec![QuickRequest::ScNames {
            input: "results/sc_clustered.rds".into(),
            output: "results/sc_named.rds".into(),
            names: Vec::new(),
        }];
        let date = "2026-11-21";
        let text = report_text(&analysis, date);
        for explanation in [
            "Each filtered Cell Ranger matrix",
            "doublets: two cells caught in one droplet",
            "The elbow plot",
            "The top markers help describe the clusters",
            "user's interpretations",
            "results/sc_cluster_names.csv",
        ] {
            assert!(text.contains(explanation), "{text}");
        }
        assert!(text.contains("10.1038/s41587-023-01767-y"));
        assert!(!text.contains("CRAN.package.harmony"));
        assert!(!text.contains("Korsunsky I, Nathan A"));
        analysis.steps[2].methods = Some("Corrected with harmony 2.0.5.".into());
        analysis.steps[3].methods = Some("Wilcoxon from presto 1.0.0.".into());
        let text = report_text(&analysis, date);
        assert!(!text.contains("10.1038/s41587-023-01767-y"), "{text}");
        assert!(text.contains("CRAN.package.harmony"));
        assert!(text.contains("Korsunsky I, Nathan A"));
        assert!(!text.contains(['—', '–']));
    }

    /// The single-cell report places what the steps saved and runs no step
    /// (Juanjose, 2026-12-12, Q1271 and Q1274).
    #[test]
    fn the_single_cell_report_places_the_saved_figures_and_runs_no_step() {
        let figure = |stem: &str, label: &str| GuidedFigure {
            file: format!("results/figures/{stem}.png"),
            label: label.into(),
            plot: None,
            table: None,
        };
        let step = |id, figures: Vec<GuidedFigure>, facts: serde_json::Value, request| {
            let mut step = GuidedStep::new(id);
            step.status = GuidedStatus::Done;
            step.figures = figures;
            step.facts = facts;
            step.requests = vec![request];
            step
        };
        let mut analysis = worked();
        analysis.kind = GuidedKind::SingleCell;
        analysis.steps = vec![
            step(
                GuidedStepId::Quality,
                vec![
                    figure("quality-check-quality-metrics", "Cell quality metrics"),
                    figure("quality-check-filter-outcomes", "Quality check outcomes"),
                ],
                serde_json::Value::Null,
                QuickRequest::ScQuality {
                    samples: Vec::new(),
                    cutoffs: Default::default(),
                    output: "results/sc_filtered.rds".into(),
                },
            ),
            // Last run before figures were saved.
            step(
                GuidedStepId::Clusters,
                Vec::new(),
                serde_json::Value::Null,
                QuickRequest::ScCluster {
                    input: "results/sc_filtered.rds".into(),
                    settings: Default::default(),
                    output: "results/sc_clustered.rds".into(),
                },
            ),
            step(
                GuidedStepId::Markers,
                vec![figure(
                    "marker-genes-marker-heatmap",
                    "Top cluster marker genes",
                )],
                serde_json::Value::Null,
                QuickRequest::ScMarkers {
                    input: "results/sc_clustered.rds".into(),
                    table: "sc_markers".into(),
                },
            ),
            step(
                GuidedStepId::Compare,
                vec![
                    figure(
                        "compare-conditions-changed-genes-by-cell-type",
                        "Genes higher and lower by cell type",
                    ),
                    figure(
                        "compare-conditions-cell-type-shares",
                        "Each sample's share of each cell type",
                    ),
                    figure(
                        "compare-conditions-cell-type-share-changes",
                        "Cell type share changes",
                    ),
                    figure(
                        "compare-conditions-volcano-B_cells-stim_vs_ctrl",
                        "Volcano: B cells: stim vs ctrl",
                    ),
                    figure(
                        "compare-conditions-volcano-CD14__Monocytes-stim_vs_ctrl",
                        "Volcano: CD14+ Monocytes: stim vs ctrl",
                    ),
                    figure(
                        "compare-conditions-volcano-Gone-stim_vs_ctrl",
                        "Volcano: A type no longer named: stim vs ctrl",
                    ),
                ],
                serde_json::json!({
                    "shares": [{"cell_type": "B cells"}],
                    "cell_types": [
                        {"cell_type": "B cells", "comparisons": [{
                            "higher": "stim", "lower": "ctrl", "table": "pb_B_cells_stim_vs_ctrl",
                            "file": "results/pseudobulk/B_cells/stim_vs_ctrl.csv"}]},
                        {"cell_type": "CD14+ Monocytes", "comparisons": [{
                            "higher": "stim", "lower": "ctrl", "table": "pb_CD14__Monocytes_stim_vs_ctrl",
                            "file": "results/pseudobulk/CD14__Monocytes/stim_vs_ctrl.csv"}]},
                    ],
                }),
                QuickRequest::ScCompare {
                    input: "results/sc_named.rds".into(),
                    samples: Vec::new(),
                    conditions: vec!["ctrl".into(), "stim".into()],
                    settings: Default::default(),
                    output: "results/sc_compared.rds".into(),
                    directory: "results/pseudobulk".into(),
                },
            ),
            step(
                GuidedStepId::Pathways,
                vec![
                    figure(
                        "pathways-enrichment-up-B_cells-stim_vs_ctrl",
                        "Pathway enrichment, higher in stim: B cells: stim vs ctrl",
                    ),
                    figure(
                        "pathways-enrichment-down-B_cells-stim_vs_ctrl",
                        "Pathway enrichment, higher in ctrl: B cells: stim vs ctrl",
                    ),
                    // Saved before 2026-12-12: both directions in one figure.
                    figure(
                        "pathways-enrichment-CD14__Monocytes-stim_vs_ctrl",
                        "Pathway enrichment: CD14+ Monocytes: stim vs ctrl",
                    ),
                ],
                serde_json::json!({"pathways": [
                    {"cell_type": "B cells", "higher": "stim", "lower": "ctrl", "tables": [
                        {"direction": "up", "table": "pw_B_cells_stim_vs_ctrl_up",
                         "file": "results/pathways/B_cells/stim_vs_ctrl_up.csv"},
                        {"direction": "down", "table": "pw_B_cells_stim_vs_ctrl_down",
                         "file": "results/pathways/B_cells/stim_vs_ctrl_down.csv"}]},
                    {"cell_type": "CD14+ Monocytes", "higher": "stim", "lower": "ctrl", "tables": [
                        {"direction": "up", "table": "pw_CD14__Monocytes_stim_vs_ctrl_up",
                         "file": "results/pathways/CD14__Monocytes/stim_vs_ctrl_up.csv"}]},
                ]}),
                QuickRequest::ScPathways {
                    input: "results/sc_compared.rds".into(),
                    organism: "human".into(),
                    cutoffs: Default::default(),
                    settings: Default::default(),
                    directory: "results/pathways".into(),
                },
            ),
        ];
        let gone = [
            "results/figures/quality-check-filter-outcomes.png",
            "results/pathways/B_cells/stim_vs_ctrl_down.csv",
        ];
        let text = report_text_in(&analysis, "2026-12-12", None, None, &|file| {
            !gone.contains(&file)
        });

        // Nothing runs a step: every chunk is shown and not run, or reads
        // a table the step saved.
        assert!(
            text.contains("code-summary: \"Code (not run here)\""),
            "{text}"
        );
        assert!(text.contains("it is shown here, not run again"), "{text}");
        assert!(text.contains("run `steps.R`"), "{text}");
        assert!(!text.contains("source(\".sandhill/quick.R\")"), "{text}");
        assert!(!text.contains("request$report"), "{text}");
        let chunks: Vec<&str> = text.split("```{r}\n").skip(1).collect();
        assert!(chunks.len() >= 10, "{text}");
        for chunk in &chunks {
            let chunk = chunk.split("```").next().unwrap();
            if chunk.contains("sandhill_quick(") {
                assert!(chunk.starts_with("#| eval: false\n"), "{chunk}");
            } else {
                assert!(
                    chunk.starts_with("#| echo: false\nknitr::kable("),
                    "{chunk}"
                );
            }
        }
        for action in [
            "sc_quality",
            "sc_cluster",
            "sc_markers",
            "sc_compare",
            "sc_pathways",
        ] {
            assert!(
                text.contains(&format!(r#""action":"{action}""#)),
                "{action}: {text}"
            );
        }

        // Each figure is the file its step saved, with its name; one that
        // has gone is said, and so is a step from before figures were saved.
        let at = |needle: &str| {
            text.find(needle)
                .unwrap_or_else(|| panic!("missing {needle}:\n{text}"))
        };
        at("![Cell quality metrics](results/figures/quality-check-quality-metrics.png)");
        at(
            "*Missing: Quality check outcomes (results/figures/quality-check-filter-outcomes.png). Run Quality check again.*",
        );
        at("*This step's figures were not saved. Run Clusters again to add them here.*");
        assert!(
            at("![Top cluster marker genes](results/figures/marker-genes-marker-heatmap.png)")
                < at("knitr::kable(utils::head(utils::read.csv(\"results/sc_markers.csv\")))")
        );

        // Compare conditions: the summary's figure first, the shares under
        // their heading, each volcano under its cell type with its table.
        let order = [
            "## Compare conditions",
            "![Genes higher and lower by cell type](",
            r#""action":"sc_compare""#,
            "knitr::kable(utils::read.csv(\"results/pseudobulk/summary.csv\", check.names = FALSE))",
            "### Cell-type shares",
            "![Each sample's share of each cell type](",
            "![Cell type share changes](",
            "knitr::kable(utils::read.csv(\"results/pseudobulk/shares.csv\", check.names = FALSE))",
            "### B cells\n",
            "![Volcano: B cells: stim vs ctrl](",
            "knitr::kable(utils::head(utils::read.csv(\"results/pseudobulk/B_cells/stim_vs_ctrl.csv\", check.names = FALSE)))",
            "### CD14+ Monocytes\n",
            "![Volcano: CD14+ Monocytes: stim vs ctrl](",
            "knitr::kable(utils::head(utils::read.csv(\"results/pseudobulk/CD14__Monocytes/stim_vs_ctrl.csv\", check.names = FALSE)))",
            // A figure no heading took is still placed.
            "![Volcano: A type no longer named: stim vs ctrl](results/figures/compare-conditions-volcano-Gone-stim_vs_ctrl.png)",
            "## Pathways",
            r#""action":"sc_pathways""#,
            "### B cells: stim vs ctrl",
            "#### Higher in stim",
            "![Pathway enrichment, higher in stim: B cells: stim vs ctrl](results/figures/pathways-enrichment-up-B_cells-stim_vs_ctrl.png)",
            "knitr::kable(utils::head(utils::read.csv(\"results/pathways/B_cells/stim_vs_ctrl_up.csv\", check.names = FALSE)))",
            "#### Higher in ctrl",
            "![Pathway enrichment, higher in ctrl: B cells: stim vs ctrl](results/figures/pathways-enrichment-down-B_cells-stim_vs_ctrl.png)",
            "*Missing: results/pathways/B\\_cells/stim\\_vs\\_ctrl\\_down.csv. Run Pathways again.*",
            "### CD14+ Monocytes: stim vs ctrl",
            // An analysis from before 2026-12-12 keeps its one figure.
            "![Pathway enrichment: CD14+ Monocytes: stim vs ctrl](results/figures/pathways-enrichment-CD14__Monocytes-stim_vs_ctrl.png)",
            "#### Higher in stim",
            "knitr::kable(utils::head(utils::read.csv(\"results/pathways/CD14__Monocytes/stim_vs_ctrl_up.csv\", check.names = FALSE)))",
        ];
        let mut from = 0;
        for needle in order {
            let found = text[from..]
                .find(needle)
                .unwrap_or_else(|| panic!("missing or out of order: {needle}\n{text}"));
            from += found + needle.len();
        }
        // Every figure once.
        assert_eq!(text.matches("](results/figures/").count(), 11, "{text}");

        // The note says what a run elsewhere does only when Clusters
        // integrated the samples (Juanjose, 2026-12-12, Q1277).
        assert!(!text.contains("integrated its samples"), "{text}");
        if let QuickRequest::ScCluster { settings, .. } = &mut analysis.steps[1].requests[0] {
            settings.integrate = true;
        }
        let integrated = report_text(&analysis, "2026-12-12");
        let (_, note) = integrated.split_once("::: {.callout-note}\n").unwrap();
        let (note, _) = note.split_once("\n:::\n").unwrap();
        for words in [
            "run `steps.R`.",
            "This analysis integrated its samples.",
            "another computer, with another R or with another number of threads",
            "about one cell in a hundred in another cluster",
            "The numbers here are the ones this analysis saved",
            "Methods names the matrix library and threads",
        ] {
            assert!(note.contains(words), "{words}: {note}");
        }
        // Apart from the note, the report is the same.
        assert_eq!(
            integrated
                .replace(SC_INTEGRATED_NOTE, "")
                .replace("\"integrate\":true", "\"integrate\":false"),
            report_text(
                &{
                    let mut plain = analysis.clone();
                    if let QuickRequest::ScCluster { settings, .. } =
                        &mut plain.steps[1].requests[0]
                    {
                        settings.integrate = false;
                    }
                    plain
                },
                "2026-12-12"
            )
        );

        // The Python Guide's report still replays its steps (Q1273).
        analysis.language = GuidedLanguage::Python;
        let python = report_text(&analysis, "2026-12-12");
        assert!(!python.contains("Code (not run here)"), "{python}");
    }

    /// A new analysis writes its first record under the record's lock, as
    /// every later change does: a runtime check found it didn't.
    #[test]
    fn a_new_analysis_writes_its_first_record_under_the_lock() {
        const LOCKED: &str = "every change to analysis.json holds its lock";
        let before = sandhill_proto::checks::checked(LOCKED);
        let dir = crate::quick::test_common::tempdir().unwrap();
        let project = made(dir.path());
        assert!(sandhill_proto::checks::checked(LOCKED) > before);
        // Making it closes the lock file. A program another test starts at
        // that moment holds a copy of every open file until it is running
        // (fork, then exec), this lock with it, so allow it that moment.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while record_locked(&project) {
            assert!(
                std::time::Instant::now() < deadline,
                "the lock is let go once it is made"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    #[test]
    fn a_record_with_a_repeated_step_can_be_saved_after_reopening() {
        let dir = crate::quick::test_common::tempdir().unwrap();
        let project = made(dir.path());
        let mut old = read(&project).unwrap();
        old.steps[0].status = GuidedStatus::Done;
        old.steps[0].sentence = Some("TP53 samples are ready.".into());
        let samples = old.steps[0].clone();
        old.steps.push(GuidedStep::new(samples.id));
        {
            let _record = record_lock(&project).unwrap();
            save_record(&project, &old).unwrap();
        }

        let mut reopened = read(&project).unwrap();
        assert_eq!(reopened.steps[0], samples);
        reopened.steps[1].sentence = Some("GAPDH quality checked.".into());
        save(&project, reopened.clone()).unwrap();
        assert_eq!(read(&project).unwrap(), reopened);
        assert_eq!(reopened.steps.len(), reopened.step_order().len());
    }

    #[test]
    fn an_older_single_cell_analysis_gains_compare_and_pathways_in_order() {
        let dir = tempfile::tempdir().unwrap();
        let project = made(dir.path());
        let mut old = read(&project).unwrap();
        old.kind = GuidedKind::SingleCell;
        old.steps = [
            GuidedStepId::Samples,
            GuidedStepId::Quality,
            GuidedStepId::Clusters,
            GuidedStepId::Markers,
            GuidedStepId::Names,
            GuidedStepId::Report,
        ]
        .into_iter()
        .map(GuidedStep::new)
        .collect();
        old.steps[4].status = GuidedStatus::Done;
        old.steps[4].facts = serde_json::json!({"annotation": "keep"});
        old.steps[5].status = GuidedStatus::Done;
        old.steps[5].sentence = Some("TP53 report written.".into());
        let mut legacy = serde_json::to_value(&old).unwrap();
        legacy["steps"][1]["requests"] = serde_json::json!([{
            "action": "sc_quality",
            "samples": [],
            "cutoffs": { "mads": 3.0, "lower_mads": 2.5, "upper_mads": 5.0, "max_mito": 20.0, "doublets": true },
            "output": "results/sc_filtered.rds"
        }]);
        fs::write(
            project.join(GUIDED_RECORD),
            serde_json::to_vec(&legacy).unwrap(),
        )
        .unwrap();

        let upgraded = read(&project).unwrap();
        assert!(
            upgraded
                .steps
                .iter()
                .map(|step| step.id)
                .eq(GuidedKind::SingleCell.steps().iter().copied())
        );
        assert_eq!(&upgraded.steps[2..5], &old.steps[2..5]);
        let QuickRequest::ScQuality { cutoffs, .. } = &upgraded.steps[1].requests[0] else {
            unreachable!();
        };
        assert_eq!(*cutoffs, sandhill_proto::ScCutoffs::default());
        for step in &upgraded.steps[5..7] {
            assert_eq!(step.status, GuidedStatus::NotRun);
        }
        assert_eq!(upgraded.steps[7], old.steps[5]);
        let report = report_text(&upgraded, "2026-11-22");
        assert!(!report.contains("## Compare conditions"));
        assert!(!report.contains("## Pathways"));
        save(&project, upgraded.clone()).unwrap();
        assert_eq!(read(&project).unwrap(), upgraded);
    }

    #[test]
    fn a_save_keeps_the_kinds_steps_and_outputs_inside() {
        let dir = tempfile::tempdir().unwrap();
        let project = made(dir.path());
        let stored = read(&project).unwrap();

        let mut newer = stored.clone();
        newer.version = 2;
        assert!(
            save(&project, newer)
                .unwrap_err()
                .to_string()
                .contains("another version")
        );

        let mut reordered = stored.clone();
        reordered.steps.swap(1, 2);
        let err = save(&project, reordered).unwrap_err().to_string();
        assert!(err.contains("in that order"), "{err}");

        let mut fewer = stored.clone();
        fewer.steps.pop();
        assert!(save(&project, fewer).is_err());

        for outside in ["../elsewhere.csv", "/tmp/x.csv"] {
            let mut escaped = stored.clone();
            escaped.steps[3].outputs = vec![outside.into()];
            assert!(save(&project, escaped).is_err(), "{outside}");
        }

        // A good save, which can't move the inputs, the report or
        // Experiment design (the daemon's own).
        let mut done = stored.clone();
        done.steps[0].status = GuidedStatus::Done;
        done.steps[1].status = GuidedStatus::Done;
        done.steps[3].outputs = vec!["results/treated_vs_control.csv".into()];
        done.inputs.clear();
        done.report_file = Some("data/counts.csv".into());
        done.design = None;
        save(&project, done).unwrap();
        let saved = read(&project).unwrap();
        assert_eq!(saved.steps[0].status, GuidedStatus::NotRun);
        assert_eq!(saved.steps[1].status, GuidedStatus::Done);
        assert_eq!(saved.steps[3].outputs, ["results/treated_vs_control.csv"]);
        assert_eq!(saved.inputs, stored.inputs);
        assert_eq!(saved.design, stored.design);
        assert_eq!(saved.report_file, None);
    }

    fn worked() -> GuidedAnalysis {
        let settings = QuickSettings {
            samples: vec!["a_1".into(), "a_2".into(), "b_1".into(), "b_2".into()],
            values: Some(QuickValues::Counts),
            ..QuickSettings::default()
        };
        let mut steps: Vec<GuidedStep> = GuidedKind::BulkRnaseq
            .steps()
            .iter()
            .map(|&id| GuidedStep::new(id))
            .collect();
        steps[0].status = GuidedStatus::Done;
        steps[0].requests = vec![QuickRequest::Load {
            file: "data/counts.csv".into(),
            sheet: None,
            name: "counts".into(),
        }];
        steps[0].sentence = Some("4 samples in 2 groups.".into());
        steps[1].status = GuidedStatus::Warning;
        steps[1].requests = vec![QuickRequest::Plot {
            plot: QuickPlot::Pca,
            table: "counts".into(),
            settings: Box::new(settings),
            output: None,
        }];
        steps[1].checks = vec![
            GuidedCheck {
                outcome: GuidedOutcome::Warning,
                text: "b_2 is more like the a samples than the other b samples.".into(),
            },
            GuidedCheck {
                outcome: GuidedOutcome::Pass,
                text: "Library sizes are similar: 21.0 to 26.4 million reads.".into(),
            },
        ];
        steps[1].left_out = vec![GuidedLeftOut {
            sample: "b_2".into(),
            reason: "Its RNA was degraded.".into(),
        }];
        steps[1].methods = Some("Samples were compared by correlation.".into());
        steps[2].status = GuidedStatus::Done;
        steps[2].methods = Some("DESeq2 used ~group with a Wald test.".into());
        // Out of date: not in the report.
        steps[3].status = GuidedStatus::OutOfDate;
        steps[3].methods = Some("clusterProfiler's enrichGO.".into());
        GuidedAnalysis {
            reads: None,
            imaging: None,
            qpcr: None,
            blots: None,
            language: Default::default(),
            version: 1,
            kind: GuidedKind::BulkRnaseq,
            name: "Treated: \"vs\" control".into(),
            inputs: vec![GuidedInput {
                bytes: None,
                role: GuidedInputRole::Counts,
                file: "data/counts.csv".into(),
                sha256: "0123456789abcdef0123".into(),
                source: "/Users/a/counts.csv".into(),
                downloaded: None,
                sample: None,
            }],
            geo_symbol_package: None,
            figure_colours: None,
            steps,
            report_file: None,
            report_sha256: None,
            design: None,
        }
    }

    /// The report's sentence about the AI is there only when a step it
    /// reports was run for one, or on its suggestion (Q1326;
    /// `docs/design/ai-guide-plan.md`).
    #[test]
    fn the_report_names_an_ai_only_for_a_step_that_ran() {
        let sentence = |analysis: &GuidedAnalysis| {
            methods_with(analysis, &completed_steps(analysis), None)
                .into_iter()
                .find(|paragraph| paragraph.starts_with("AI assistance"))
        };
        let entry = |agent: Option<&str>| sandhill_proto::GuideHistory {
            at_ms: 1,
            elapsed_ms: Some(1),
            author: agent.map(|agent| sandhill_proto::GuideAuthor {
                agent: agent.into(),
                conversation: "one".into(),
                model: None,
            }),
            changes: Vec::new(),
            made_from: None,
            stopped_ms: None,
            unsaved: None,
            applied: None,
        };
        for (kind, name) in [
            (GuidedKind::BulkRnaseq, "Find changed genes"),
            (GuidedKind::BulkAtacseq, "Find changed regions"),
            (GuidedKind::ChipCut, "Find changed regions"),
        ] {
            let mut analysis = worked();
            analysis.kind = kind;
            // Run by hand only.
            analysis.steps[2].history = vec![entry(None)];
            assert_eq!(sentence(&analysis), None);
            // A suggestion applied and the step not run again since: it is
            // out of date, and the report leaves it out.
            analysis.steps[2].history.push(entry(Some("Codex")));
            analysis.steps[2].status = GuidedStatus::OutOfDate;
            assert_eq!(sentence(&analysis), None);
            // Run again with it, by hand.
            analysis.steps[2].history.push(entry(None));
            analysis.steps[2].status = GuidedStatus::Done;
            let said = sentence(&analysis).unwrap();
            assert!(
                said.contains(&format!("for {name} by Codex, with")),
                "{said}"
            );
            // A run asked for and stopped is in no result.
            let mut stopped = entry(Some("Codex"));
            (stopped.elapsed_ms, stopped.stopped_ms) = (None, Some(1));
            analysis.steps[2].history = vec![entry(None), stopped];
            assert_eq!(sentence(&analysis), None);
        }
    }

    #[test]
    fn the_report_has_the_done_steps_their_checks_and_only_the_references_used() {
        let mut analysis = worked();
        analysis.steps[0].left_out = vec![
            GuidedLeftOut {
                sample: "other_1".into(),
                reason: "Not part of the experiment.".into(),
            },
            GuidedLeftOut {
                sample: "other_2".into(),
                reason: String::new(),
            },
        ];
        let text = report_text(&analysis, "2026-11-21");
        assert!(
            text.starts_with("---\ntitle: \"Treated: \\\"vs\\\" control\"\n"),
            "{text}"
        );
        assert!(text.contains("    code-fold: true\n"));
        assert!(text.contains("    embed-resources: true\n"));
        assert!(text.contains("execute:\n  warning: false\n  message: false\n"));
        assert!(text.contains(
            "A Bulk RNA-seq analysis made with Sandhill, reported on 2026-11-21, from the count table `data/counts.csv` (SHA-256 `0123456789ab`)."
        ));
        // Bulk RNA-seq places what its steps saved: no setup runs, and the
        // note says the code is shown, not run.
        assert!(!text.contains("source(\".sandhill/quick.R\")"));
        assert!(text.contains("it is shown here, not run again"));
        for label in [
            "## Your samples",
            "## Quality check",
            "## Find changed genes",
        ] {
            assert!(text.contains(label), "{label}");
        }
        assert!(
            !text.contains("## Pathways"),
            "out of date steps are left out"
        );
        assert!(!text.contains("## Report"));
        assert!(text.contains(
            "- **Warning:** b_2 is more like the a samples than the other b samples.\n- Library sizes are similar"
        ));
        assert!(text.contains("- b_2: Its RNA was degraded."));
        assert!(text.contains(
            "Left out in Your samples:\n\n- other_1: Not part of the experiment.\n- other_2\n"
        ));
        assert!(text.contains("4 samples in 2 groups."));
        let line = run::recorded_line(&analysis.steps[1].requests[0]).unwrap();
        assert!(
            text.contains(&format!("```{{r}}\n#| eval: false\n{line}\n```")),
            "{text}"
        );
        assert!(text.contains(
            "## Methods\n\nSamples were compared by correlation.\n\nDESeq2 used ~group with a Wald test."
        ));
        assert!(text.contains("Genome Biology* 15:550"));
        assert!(!text.contains("clusterProfiler 4.0"), "Pathways didn't run");
        assert!(!text.contains("edgeR v4"));
        assert!(!text.contains('\u{2013}') && !text.contains('\u{2014}'));
    }

    #[test]
    fn author_methods_name_the_originals_matching_rounding_and_symbols() {
        let mut analysis = worked();
        let counts = &mut analysis.inputs[0];
        counts.role = GuidedInputRole::AuthorCounts;
        counts.downloaded = Some(GuidedDownload {
            accession: "GSE1".into(),
            genome: String::new(),
            date: "2026-11-21".into(),
            sha256: String::new(),
            authors: Some(GuidedAuthorCounts {
                files: vec![
                    GuidedAuthorFile {
                        name: "a.genes.results.gz".into(),
                        url: "https://example.com/a.genes.results.gz".into(),
                        sha256: "abcdef".into(),
                    },
                    GuidedAuthorFile {
                        name: "b.genes.results.gz".into(),
                        url: "https://example.com/b.genes.results.gz".into(),
                        sha256: "123456".into(),
                    },
                ],
                matches: vec![
                    GuidedAuthorMatch {
                        column: "original A".into(),
                        gsm: "GSM1".into(),
                        method: GeoMatchMethod::SampleFile,
                    },
                    GuidedAuthorMatch {
                        column: "original B".into(),
                        gsm: "GSM2".into(),
                        method: GeoMatchMethod::Ai,
                    },
                ],
                rounded_from: Some("RSEM".into()),
                gene_symbols: true,
            }),
        });
        let text = report_text(&analysis, "2026-11-23");
        assert!(text.contains(
            "Estimated counts were downloaded from the authors' files on GEO (GSE1) on 2026-11-21."
        ));
        assert!(
            text.contains("RSEM estimated counts were rounded to whole numbers before analysis.")
        );
        assert!(text.contains(
            "as listed in the samples sheet (from the GEO sample's file: 1; AI suggestions accepted: 1)."
        ));
        assert!(text.contains("https://example.com/a.genes.results.gz (SHA-256 `abcdef`)"));
        assert!(text.contains("https://example.com/b.genes.results.gz (SHA-256 `123456`)"));
        assert!(text.contains("Gene symbols came from the authors' count files."));
        assert!(!text.contains("NCBI-generated"));
    }

    #[test]
    fn python_report_methods_keep_the_recorded_wrapper_privacy_state() {
        let dir = tempfile::tempdir().unwrap();
        let project = made(dir.path());
        let mut analysis = read(&project).unwrap();
        analysis.kind = GuidedKind::SingleCell;
        analysis.language = GuidedLanguage::Python;
        let mut step = GuidedStep::new(GuidedStepId::Quality);
        step.status = GuidedStatus::Warning;
        step.methods = Some("Python 3.12, CPU mode, with OmicVerse 2.4.3.".into());
        step.facts = serde_json::json!({
            "python": {"omicverse_privacy": "protection_not_confirmed"}
        });
        analysis.steps = vec![step];
        let report = report_text(&analysis, "2026-11-27");
        assert!(report.contains("CPU mode, with OmicVerse 2.4.3"));
        assert!(
            report.contains("Protection not confirmed for this kernel during the recorded run.")
        );
    }

    /// A CUT&RUN plan's report starts its methods with the plan (phase 5
    /// of `docs/design/chip-cut-plan.md`), as Bulk RNA-seq's does.
    #[test]
    fn a_cut_and_run_plans_report_starts_with_the_plan() {
        let dir = tempfile::tempdir().unwrap();
        let project = create_plan(
            GuidedKind::ChipCut,
            dir.path().to_str().unwrap(),
            "LNCaP AR CUT&RUN",
        )
        .unwrap();
        let answers = sandhill_proto::DesignAnswers {
            samples: Some(sandhill_proto::DesignSamples::Cells),
            kept: Some(sandhill_proto::DesignKept::Fresh),
            organism: Some(sandhill_proto::DesignOrganism::Human),
            groups: vec![
                sandhill_proto::DesignGroup::new("Vehicle", 3),
                sandhill_proto::DesignGroup::new("R1881", 3),
            ],
            collected: Some(sandhill_proto::DesignCollected::AtOnce),
            chip: Some(sandhill_proto::ChipPlan {
                method: Some(sandhill_proto::ChipPlanMethod::CutRun),
                antibody: "AR".into(),
                cells: Some(sandhill_proto::ChipCells::From100000),
                across: Some(sandhill_proto::ChipAcross::Yes),
                ..Default::default()
            }),
            ..sandhill_proto::DesignAnswers::first_for(GuidedKind::ChipCut)
        };
        super::super::design::save(&project, answers).unwrap();
        let (files, _) = super::super::design::write_sheet(&project, "2026-12-11").unwrap();
        super::super::design::finish_sheet(
            &project,
            &sandhill_proto::DesignSheet {
                files,
                pdf: None,
                note: None,
                date: "2026-12-11".into(),
            },
        )
        .unwrap();
        let analysis = read(&project).unwrap();
        let methods = report_methods(&analysis, &completed_steps(&analysis));
        assert!(
            methods[0].starts_with("The experiment was planned in Sandhill before sequencing")
                && methods[0].contains("CUT&RUN of AR in fresh cells"),
            "{methods:?}"
        );
    }

    /// The Report step shows the Methods it wrote, the AI's part with them
    /// (Juanjose, 2026-12-22 for Python's Guide, 2026-12-23 for the others),
    /// as they are now: written again after another run, nothing older stays.
    #[test]
    fn a_report_step_shows_the_methods_of_its_report() {
        use GuidedKind::*;
        for (kind, language) in [
            (SingleCell, GuidedLanguage::Python),
            (BulkAtacseq, GuidedLanguage::R),
            (ChipCut, GuidedLanguage::R),
            (Rtqpcr, GuidedLanguage::R),
            (WesternBlot, GuidedLanguage::R),
        ] {
            shows_the_methods_of_its_report(kind, language);
        }
    }

    fn shows_the_methods_of_its_report(kind: GuidedKind, language: GuidedLanguage) {
        let dir = tempfile::tempdir().unwrap();
        let project = made(dir.path());
        let cells = "results/sc_cells.csv";
        std::fs::create_dir_all(project.join("results")).unwrap();
        std::fs::write(project.join(cells), "cell\n1\n").unwrap();
        let shown_now = || {
            let analysis = read(&project).unwrap();
            let report = analysis.steps.into_iter();
            let mut report = report.filter(|step| step.id == GuidedStepId::Report);
            report.next().unwrap().methods.unwrap()
        };
        let run_by = |agent: Option<&str>| {
            let mut analysis = read(&project).unwrap();
            analysis.kind = kind;
            analysis.language = language;
            let mut step = GuidedStep::new(GuidedStepId::Quality);
            step.status = GuidedStatus::Done;
            step.outputs = vec![cells.into()];
            step.methods = Some("Python 3.12, CPU mode, with OmicVerse 2.4.3.".into());
            step.history = vec![sandhill_proto::GuideHistory {
                at_ms: 1,
                elapsed_ms: Some(2),
                author: agent.map(|agent| sandhill_proto::GuideAuthor {
                    agent: agent.into(),
                    conversation: "one".into(),
                    model: None,
                }),
                changes: Vec::new(),
                made_from: None,
                stopped_ms: None,
                unsaved: None,
                applied: None,
            }];
            analysis.steps = vec![step, GuidedStep::new(GuidedStepId::Report)];
            let lock = record_lock(&project).unwrap();
            save_record(&project, &analysis).unwrap();
            drop(lock);
            let written = write_report(&project).unwrap();
            let report = std::fs::read_to_string(project.join(written.file)).unwrap();
            let shown = shown_now();
            for paragraph in shown.split("\n\n") {
                assert!(report.contains(paragraph), "{paragraph} in {report}");
            }
            assert_eq!(
                shown.matches("AI assistance contributed").count(),
                report.matches("AI assistance contributed").count()
            );
            shown
        };
        assert!(!run_by(None).contains("AI assistance"));
        assert!(run_by(Some("Codex")).contains("run requests for Quality check by Codex"));
        // With a figure from a notebook, the notebooks' sentence too.
        let notebooks = super::super::guide_work::MORE_METHODS;
        assert!(!shown_now().contains(notebooks));
        let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+aPgAAAABJRU5ErkJggg==";
        let author = sandhill_proto::GuideAuthor {
            agent: "Codex".into(),
            conversation: "one".into(),
            model: None,
        };
        let wanted = serde_json::json!({"name": "cells", "files": [cells]});
        let made = super::super::guide_work::create_notebook(
            &project,
            serde_json::from_value(wanted).unwrap(),
            author,
        )
        .unwrap();
        super::super::guide_work::add_figure(&project, &made.file, "Cells", "x = 1".into(), png)
            .unwrap();
        let again = run_by(Some("Claude Code"));
        assert_eq!(again.matches(notebooks).count(), 1, "{again}");
        assert!(again.contains("Quality check by Claude Code"), "{again}");
        assert!(!again.contains("Codex"), "{again}");
    }

    #[test]
    fn python_report_separates_legacy_methods_into_one_paragraph_per_step() {
        let dir = tempfile::tempdir().unwrap();
        let project = made(dir.path());
        let mut analysis = read(&project).unwrap();
        analysis.kind = GuidedKind::SingleCell;
        analysis.language = GuidedLanguage::Python;
        let runtime = "Python 3.12.12, CPU mode, with OmicVerse 2.4.3. Environment: Sandhill's pinned sandhill-omicverse. Sandhill blocked OmicVerse’s location lookup and usage report during this analysis.";
        let python = serde_json::json!({
            "python_version": "3.12.12", "omicverse_version": "2.4.3", "pinned": true
        });
        let mut samples = GuidedStep::new(GuidedStepId::Samples);
        samples.status = GuidedStatus::Done;
        samples.methods = Some("The conditions were control and stimulated.".into());
        samples.facts = serde_json::json!({"python": python, "methods": format!("Read filtered 10x matrices with Scanpy in {runtime}")});
        let mut quality = GuidedStep::new(GuidedStepId::Quality);
        quality.status = GuidedStatus::Done;
        quality.methods = Some(format!(
            "Read filtered 10x matrices with Scanpy in {runtime} Low-quality cells were removed."
        ));
        quality.facts = serde_json::json!({"python": python, "methods": quality.methods});
        analysis.steps = vec![samples, quality];
        assert_eq!(
            report_methods(&analysis, &completed_steps(&analysis)),
            [
                runtime,
                "The conditions were control and stimulated. Scanpy read the filtered 10x matrices and counted cells and genes in each sample.",
                "Low-quality cells were removed."
            ],
        );
    }

    #[test]
    fn a_changed_report_is_never_written_over() {
        let dir = tempfile::tempdir().unwrap();
        let project = made(dir.path());
        let first = write_report(&project).unwrap();
        assert_eq!(first.file, "report.qmd");
        assert!(project.join(".sandhill/quick.R").is_file());
        let analysis = read(&project).unwrap();
        assert_eq!(analysis.report_file.as_deref(), Some("report.qmd"));
        let report = analysis
            .steps
            .iter()
            .find(|s| s.id == GuidedStepId::Report)
            .unwrap();
        assert_eq!(report.status, GuidedStatus::Done);
        assert_eq!(report.outputs[0], "report.qmd");
        assert!(
            report
                .outputs
                .iter()
                .any(|file| file == "report-slides.qmd")
        );

        // Unchanged: written again in place.
        assert_eq!(write_report(&project).unwrap().file, "report.qmd");

        fs::write(project.join("report.qmd"), "my notes").unwrap();
        assert_eq!(write_report(&project).unwrap().file, "report-2.qmd");
        assert_eq!(
            fs::read_to_string(project.join("report.qmd")).unwrap(),
            "my notes"
        );
        assert_eq!(write_report(&project).unwrap().file, "report-2.qmd");

        fs::write(project.join("report-2.qmd"), "more notes").unwrap();
        assert_eq!(write_report(&project).unwrap().file, "report-3.qmd");
        assert_eq!(
            fs::read_to_string(project.join("report-2.qmd")).unwrap(),
            "more notes"
        );
        assert_eq!(
            read(&project).unwrap().report_file.as_deref(),
            Some("report-3.qmd")
        );
        mark_rendered(&project, "report-3.html").unwrap();
        let outputs = read(&project)
            .unwrap()
            .steps
            .iter()
            .find(|step| step.id == GuidedStepId::Report)
            .unwrap()
            .outputs
            .clone();
        assert_eq!(outputs.first().map(String::as_str), Some("report-3.qmd"));
        assert_eq!(outputs.last().map(String::as_str), Some("report-3.html"));
        assert!(
            outputs.iter().any(|file| file == "report-3-slides.qmd"),
            "{outputs:?}"
        );
    }

    #[test]
    fn reports_go_only_to_report_files() {
        assert!(report_name("report.qmd"));
        assert!(report_name("report-12.qmd"));
        assert!(!report_name("report-1.qmd"));
        assert!(!report_name("data/counts.csv"));
        assert!(!report_name("../report.qmd"));
    }

    #[test]
    fn each_comparison_has_its_own_heading_with_its_own_figures() {
        let output = |higher: &str| QuickDeOutput {
            name: format!("counts_{higher}_vs_control"),
            comparison: QuickComparison {
                higher: higher.into(),
                lower: "control".into(),
            },
            contrast: QuickDeContrast::Levels {
                factor: "group".into(),
                higher: higher.into(),
                lower: "control".into(),
                at: vec![],
            },
        };
        let load = |name: &str| QuickRequest::Load {
            file: format!("results/{name}.csv"),
            sheet: None,
            name: name.into(),
        };
        let plot = |plot, table: &str| QuickRequest::Plot {
            plot,
            table: table.into(),
            settings: Box::default(),
            output: None,
        };
        let enrich = |table: &str| QuickRequest::Enrich {
            table: table.into(),
            settings: Box::new(QuickEnrichSettings {
                gene: "gene".into(),
                ids: GeneIds::Ensembl,
                organism: "human".into(),
                fc: "log2FoldChange".into(),
                padj: "padj".into(),
                pvalue: None,
                cutoffs: QuickCutoffs::default(),
                choices: QuickEnrichChoices::default(),
                comparison: None,
                object: format!("{table}_pathways"),
                tables: vec![format!("{table}_go_up"), format!("{table}_go_down")],
                directory: "results".into(),
                regions: None,
            }),
        };
        let differential = QuickRequest::Differential {
            table: "counts".into(),
            settings: Box::new(QuickDeSettings {
                chip: false,
                fragments: false,
                method: QuickDeMethod::Deseq2,
                design: QuickDeDesign {
                    formula: "~ group".into(),
                    factors: vec![],
                    numeric: None,
                    combined: None,
                },
                reduced: None,
                batch: QuickDeBatch::default(),
                shrink: false,
                quality_weights: false,
                low_expression: None,
                gene: "gene".into(),
                label: None,
                samples: vec![],
                cutoffs: QuickCutoffs::default(),
                outputs: vec![output("metastasis"), output("GBM")],
                normalized: "counts_normalized".into(),
                directory: "results".into(),
                library_sizes: None,
                normalise: None,
                annotation_file: None,
            }),
        };
        let (m, g) = ("counts_metastasis_vs_control", "counts_GBM_vs_control");
        let mut analysis = worked();
        analysis.steps[2].requests = vec![
            analysis.steps[0].requests[0].clone(),
            differential.clone(),
            plot(QuickPlot::Volcano, m),
            plot(QuickPlot::Volcano, g),
        ];
        analysis.steps[3].status = GuidedStatus::Done;
        analysis.steps[3].requests = vec![
            load(m),
            enrich(m),
            load(g),
            enrich(g),
            plot(QuickPlot::EnrichDot, &format!("{m}_go_up")),
            plot(QuickPlot::EnrichmentDot, &format!("{m}_pathways")),
            plot(QuickPlot::EnrichDot, &format!("{g}_go_down")),
            plot(QuickPlot::EnrichmentBar, &format!("{g}_pathways")),
        ];
        let text = report_text(&analysis, "2026-11-21");
        let line = |request: &QuickRequest| run::recorded_line(request).unwrap();
        // Everything in this order, each found after the one before.
        let mut from = 0;
        for needle in [
            "## Quality check".to_string(),
            "## Find changed genes".into(),
            line(&analysis.steps[0].requests[0]),
            line(&differential),
            "### metastasis vs control".into(),
            line(&plot(QuickPlot::Volcano, m)),
            "### GBM vs control".into(),
            line(&plot(QuickPlot::Volcano, g)),
            "## Pathways".into(),
            "### metastasis vs control".into(),
            line(&load(m)),
            line(&enrich(m)),
            line(&plot(QuickPlot::EnrichDot, &format!("{m}_go_up"))),
            line(&plot(QuickPlot::EnrichmentDot, &format!("{m}_pathways"))),
            "### GBM vs control".into(),
            line(&load(g)),
            line(&enrich(g)),
            line(&plot(QuickPlot::EnrichDot, &format!("{g}_go_down"))),
            line(&plot(QuickPlot::EnrichmentBar, &format!("{g}_pathways"))),
            "## Methods".into(),
        ] {
            let found = text[from..]
                .find(&needle)
                .unwrap_or_else(|| panic!("{needle} missing after byte {from}:\n{text}"));
            from += found + needle.len();
        }
        let quality = &text[text.find("## Quality check").unwrap()..text.find("## Find").unwrap()];
        assert!(!quality.contains("###"), "one chunk without comparisons");
    }

    #[test]
    fn the_report_cites_the_pathway_tools_and_gene_sets_its_methods_name() {
        let cited = |methods: &str| {
            let mut analysis = worked();
            analysis.steps[3].status = GuidedStatus::Done;
            analysis.steps[3].methods = Some(methods.into());
            let text = report_text(&analysis, "2026-11-21");
            assert!(!text.contains('\u{2013}') && !text.contains('\u{2014}'));
            text
        };
        let ora = cited(
            "Over-representation analysis with clusterProfiler, run through PubOmixR's runEnrichment: the 40 genes higher and the 40 genes lower (adjusted p below 0.05 and |log2 fold change| above 1) were tested apart against the 1,559 genes tested (the background), for Gene Ontology biological process terms from org.Hs.eg.db 3.23.1. R 4.6.2; PubOmixR 0.1.0 (commit 7604a8b), clusterProfiler 4.20.3, org.Hs.eg.db 3.23.1.",
        );
        for used in [
            "clusterProfiler 4.0",
            "https://github.com/vascbio/PubOmixR",
            "Gene ontology: tool for the unification of biology",
            "The Gene Ontology knowledgebase in 2026",
        ] {
            assert!(ora.contains(used), "{used}");
        }
        for unused in [
            "Fast gene set enrichment analysis",
            "g:Profiler: interoperable",
            "Kyoto Encyclopedia",
            "Reactome Knowledgebase",
            "WikiPathways 2024",
            "MSigDB) 3.0",
        ] {
            assert!(!ora.contains(unused), "{unused}");
        }
        let gsea = cited(
            "Gene set enrichment analysis with fgsea, run through PubOmixR's runEnrichment: the 1,559 genes with a p-value were ranked and tested for KEGG pathways, downloaded through the geneset package on 2026-11-21 and saved as results/genesets/kegg-human-2026-11-21.gmt. fgsea ran after set.seed(1).",
        );
        assert!(gsea.contains("Fast gene set enrichment analysis"));
        assert!(gsea.contains("Kyoto Encyclopedia"));
        assert!(!gsea.contains("clusterProfiler 4.0"));
        assert!(!gsea.contains("Gene ontology: tool"));
        let gost = cited(
            "Over-representation analysis with g:Profiler (gprofiler2's gost), run through PubOmixR's runEnrichment, for transcription factor targets from MSigDB (collection C3, TFT:GTRD).",
        );
        assert!(gost.contains("g:Profiler: interoperable"));
        assert!(gost.contains("gprofiler2: an R package"));
        assert!(gost.contains("Molecular signatures database (MSigDB) 3.0"));
    }

    #[test]
    fn a_saved_analysis_keeps_a_gmt_file_by_its_copy_in_data() {
        let dir = tempfile::tempdir().unwrap();
        let project = made(dir.path());
        let outside = dir.path().join("sets.gmt");
        fs::write(&outside, "Mine\tTEST:1\tA\tB\n").unwrap();
        let mut analysis = read(&project).unwrap();
        analysis.steps[3].requests = vec![QuickRequest::Enrich {
            table: "de".into(),
            settings: Box::new(QuickEnrichSettings {
                gene: "gene".into(),
                ids: GeneIds::Symbol,
                organism: "human".into(),
                fc: "log2FoldChange".into(),
                padj: "padj".into(),
                pvalue: Some("pvalue".into()),
                cutoffs: QuickCutoffs::default(),
                choices: QuickEnrichChoices {
                    method: QuickEnrichMethod::Fgsea,
                    sets: QuickGeneSets::Gmt,
                    gmt: Some(outside.to_string_lossy().into_owned()),
                    ..QuickEnrichChoices::default()
                },
                comparison: None,
                object: "gsea".into(),
                tables: vec!["gsea_sets".into()],
                directory: "results".into(),
                regions: None,
            }),
        }];
        save(&project, analysis).unwrap();
        let QuickRequest::Enrich { settings, .. } = &read(&project).unwrap().steps[3].requests[0]
        else {
            panic!("an enrichment");
        };
        assert_eq!(settings.choices.gmt.as_deref(), Some("data/sets.gmt"));
    }

    mod record_rules {
        //! The analysis record's rules that a property test can try
        //! (`docs/design/property-tests-plan.md`, section 3.4), on one real
        //! analysis folder per test.
        use super::*;
        use proptest::prelude::*;
        use proptest::test_runner::TestRunner;

        fn runner() -> TestRunner {
            TestRunner::new(ProptestConfig {
                source_file: Some(file!()),
                ..ProptestConfig::default()
            })
        }

        fn status() -> impl Strategy<Value = GuidedStatus> {
            prop::sample::select(vec![
                GuidedStatus::NotRun,
                GuidedStatus::Done,
                GuidedStatus::Warning,
                GuidedStatus::OutOfDate,
            ])
        }

        fn kind() -> impl Strategy<Value = GuidedKind> {
            prop::sample::select(vec![
                GuidedKind::BulkRnaseq,
                GuidedKind::BulkAtacseq,
                GuidedKind::Immunofluorescence,
                GuidedKind::SingleCell,
            ])
        }

        /// How a sent record's steps differ from the Guide's order.
        #[derive(Debug, Clone)]
        enum Steps {
            Same,
            Shuffled(Vec<prop::sample::Index>),
            Dropped(prop::sample::Index),
            Repeated(prop::sample::Index),
            Foreign,
        }

        fn steps() -> impl Strategy<Value = Steps> {
            prop_oneof![
                3 => Just(Steps::Same),
                1 => prop::collection::vec(any::<prop::sample::Index>(), 1..6).prop_map(Steps::Shuffled),
                1 => any::<prop::sample::Index>().prop_map(Steps::Dropped),
                1 => any::<prop::sample::Index>().prop_map(Steps::Repeated),
                1 => Just(Steps::Foreign),
            ]
        }

        /// A save takes only version 1 records of the analysis's own kind and
        /// language, with every step in the Guide's order (`save`); what it
        /// takes reads back as sent.
        #[test]
        fn a_save_takes_only_records_of_the_analysis_own_shape() {
            let dir = crate::quick::test_common::tempdir().unwrap();
            let project = made(dir.path());
            let inputs = (
                prop_oneof![4 => Just(VERSION), 1 => 0..4u32],
                prop_oneof![4 => Just(GuidedKind::BulkRnaseq), 1 => kind()],
                prop_oneof![4 => Just(GuidedLanguage::R), 1 => Just(GuidedLanguage::Python)],
                steps(),
                prop::collection::vec(status(), 8),
            );
            runner()
                .run(&inputs, |(version, kind, language, shape, statuses)| {
                    let stored = read(&project).unwrap();
                    let mut sent = stored.clone();
                    sent.version = version;
                    sent.kind = kind;
                    sent.language = language;
                    for (step, status) in sent.steps.iter_mut().zip(&statuses) {
                        step.status = *status;
                    }
                    match shape {
                        Steps::Same => {}
                        Steps::Shuffled(swaps) => {
                            for (i, swap) in swaps.iter().enumerate() {
                                let n = sent.steps.len();
                                sent.steps.swap(i % n, swap.index(n));
                            }
                        }
                        Steps::Dropped(at) => {
                            let n = sent.steps.len();
                            sent.steps.remove(at.index(n));
                        }
                        Steps::Repeated(at) => {
                            let n = sent.steps.len();
                            let copy = sent.steps[at.index(n)].clone();
                            sent.steps.push(copy);
                        }
                        Steps::Foreign => sent.steps.push(GuidedStep::new(GuidedStepId::FindCells)),
                    }
                    let ordered = sent
                        .steps
                        .iter()
                        .map(|step| step.id)
                        .eq(stored.step_order().iter().copied());
                    let takes = version == VERSION
                        && kind == stored.kind
                        && language == stored.language
                        && ordered;
                    let saved = save(&project, sent.clone());
                    prop_assert_eq!(saved.is_ok(), takes, "{:?}", saved);
                    let now = read(&project).unwrap();
                    if takes {
                        // Experiment design stays as the daemon keeps it.
                        let mut kept = sent;
                        kept.steps[0] = stored.steps[0].clone();
                        prop_assert_eq!(now, kept);
                    } else {
                        prop_assert_eq!(now, stored);
                    }
                    Ok(())
                })
                .unwrap();
        }

        /// Step ids are unique and in the Guide's order: every kind, in
        /// either language, lists each step once, and a new analysis records
        /// its steps in that order (the app finds a step by its id).
        #[test]
        fn every_kind_lists_each_step_once_in_order() {
            for kind in [
                GuidedKind::BulkRnaseq,
                GuidedKind::BulkAtacseq,
                GuidedKind::Immunofluorescence,
                GuidedKind::SingleCell,
            ] {
                for language in [GuidedLanguage::R, GuidedLanguage::Python] {
                    let steps = kind.steps_in(language);
                    let unique: HashSet<_> = steps.iter().collect();
                    assert_eq!(unique.len(), steps.len(), "{kind:?} {language:?}");
                    assert!(!steps.is_empty());
                }
            }
            let dir = crate::quick::test_common::tempdir().unwrap();
            let made = read(&made(dir.path())).unwrap();
            assert!(
                made.steps
                    .iter()
                    .map(|s| s.id)
                    .eq(made.step_order().iter().copied())
            );
        }

        /// Every saved analysis an older build wrote still loads, and saves
        /// again (`read`): records without a language (older than Python
        /// analyses), single-cell records without the steps added since
        /// (Compare conditions and Pathways came on 2026-11-22), and records
        /// with a step written twice. Each loads with every step in the
        /// Guide's order, keeping the first copy of a repeated step and what
        /// every step recorded.
        #[test]
        fn every_older_record_loads_and_saves_again() {
            let dir = crate::quick::test_common::tempdir().unwrap();
            let project = made(dir.path());
            let fresh = read(&project).unwrap();
            let inputs = (
                any::<bool>(),
                any::<bool>(),
                prop::collection::vec((any::<bool>(), status()), 9),
                prop::collection::vec(
                    (any::<prop::sample::Index>(), any::<prop::sample::Index>()),
                    0..3,
                ),
                any::<bool>(),
            );
            runner()
                .run(
                    &inputs,
                    |(single_cell, python, kept, repeats, unnamed_language)| {
                        let mut old = fresh.clone();
                        if single_cell {
                            old.kind = GuidedKind::SingleCell;
                            old.language = if python {
                                GuidedLanguage::Python
                            } else {
                                GuidedLanguage::R
                            };
                        }
                        let order = old.step_order();
                        let mut steps = Vec::new();
                        for (n, (id, (keep, status))) in order.iter().zip(&kept).enumerate() {
                            // Only a single-cell record lacks steps added since.
                            if *keep || !single_cell {
                                let mut step = GuidedStep::new(*id);
                                step.status = *status;
                                step.sentence = Some(format!("TP53 step {n}"));
                                steps.push(step);
                            }
                        }
                        prop_assume!(!steps.is_empty());
                        let firsts = steps.clone();
                        for (which, at) in &repeats {
                            let mut copy = steps[which.index(steps.len())].clone();
                            copy.sentence = Some("GAPDH: a later copy".into());
                            let at = at.index(steps.len() + 1);
                            // A copy comes after the step it repeats.
                            let first = steps.iter().position(|s| s.id == copy.id).unwrap();
                            steps.insert(at.max(first + 1), copy);
                        }
                        old.steps = steps;
                        let mut record = serde_json::to_value(&old).unwrap();
                        if unnamed_language && old.language == GuidedLanguage::R {
                            record.as_object_mut().unwrap().remove("language");
                        }
                        fs::write(
                            project.join(GUIDED_RECORD),
                            serde_json::to_vec(&record).unwrap(),
                        )
                        .unwrap();

                        let loaded = read(&project).unwrap();
                        prop_assert!(
                            loaded.steps.iter().map(|s| s.id).eq(order.iter().copied()),
                            "{:?}",
                            loaded.steps.iter().map(|s| s.id).collect::<Vec<_>>()
                        );
                        for first in &firsts {
                            let step = loaded.steps.iter().find(|s| s.id == first.id).unwrap();
                            prop_assert_eq!(step, first);
                        }
                        save(&project, loaded.clone()).unwrap();
                        prop_assert_eq!(read(&project).unwrap(), loaded);
                        Ok(())
                    },
                )
                .unwrap();
        }
    }
}
