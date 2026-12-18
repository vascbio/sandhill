//! Bulk RNA-seq from FASTQ files. The daemon owns the review and the record;
//! a job owns the work so that it outlives a connection or daemon restart.

pub(crate) mod atac_samples;
mod cells;
mod check;
pub(crate) mod chip_samples;
pub mod compare;
pub(crate) mod counts;
pub(crate) mod experiments;
mod failure;
pub(crate) mod find;
pub mod pipeline;
pub(crate) mod plan;
pub(crate) mod reference;
pub mod run;
pub(super) mod summary;
pub(crate) mod tools;

use std::collections::HashMap;
use std::fmt::Write;
use std::fs::{self, File};
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use sandhill_proto::{
    AtacAssignment, AtacReadGroups, AtacSample, ChipChoice, GuidedAnalysis, GuidedInput,
    GuidedInputRole, GuidedKind, GuidedLanguage, GuidedReads, QuickCard, ReadsSelection,
};

use super::{folder, guided};

/// The name shown beside a gene ID in GENCODE tables (Q1371).
fn display_gene_name(id: &str, name: &str) -> String {
    fn without_version(id: &str) -> std::borrow::Cow<'_, str> {
        let suffix = "_PAR_Y";
        let stem = id.strip_suffix(suffix).unwrap_or(id);
        match stem.rsplit_once('.') {
            Some((base, version))
                if !version.is_empty() && version.bytes().all(|b| b.is_ascii_digit()) =>
            {
                if stem.len() == id.len() {
                    base.into()
                } else {
                    format!("{base}{suffix}").into()
                }
            }
            _ => id.into(),
        }
    }
    let name = name.trim();
    let bare = without_version(id);
    if name.is_empty() || name == "NA" || without_version(name) == bare {
        bare.into_owned()
    } else {
        name.to_owned()
    }
}

/// The first read's length in a FASTQ file, for Experiment design.
pub(crate) fn first_read_length(path: &Path) -> Option<u32> {
    check::first_read_length(path)
}

pub(crate) struct FileLock(File);

impl Drop for FileLock {
    fn drop(&mut self) {
        // A fork can inherit the descriptor until exec. Unlock even if
        // closing our copy would leave the inherited one open.
        let _ = self.0.unlock();
    }
}

pub(crate) fn create(
    parent: &str,
    name: &str,
    selection: ReadsSelection,
    language: Option<GuidedLanguage>,
) -> Result<PathBuf> {
    create_with_groups(parent, name, selection, language, None)
}

pub(crate) fn create_atac(
    parent: &str,
    name: &str,
    selection: ReadsSelection,
    groups: Vec<AtacAssignment>,
    needs_confirmation: bool,
    chip: Option<ChipChoice>,
) -> Result<PathBuf> {
    if let Some(chip) = &chip {
        ensure!(
            chip.method.built(),
            "{} comes in a later version of Sandhill. For now, ChIP-seq can be analysed here.",
            chip.method.label()
        );
    }
    create_with_groups(
        parent,
        name,
        selection,
        None,
        Some((groups, needs_confirmation, chip)),
    )
}

fn create_with_groups(
    parent: &str,
    name: &str,
    mut selection: ReadsSelection,
    language: Option<GuidedLanguage>,
    groups: Option<(Vec<AtacAssignment>, bool, Option<ChipChoice>)>,
) -> Result<PathBuf> {
    let single_cell = language.is_some();
    let kind = if single_cell {
        GuidedKind::SingleCell
    } else if groups.as_ref().is_some_and(|(_, _, chip)| chip.is_some()) {
        GuidedKind::ChipCut
    } else if groups.is_some() {
        GuidedKind::BulkAtacseq
    } else {
        GuidedKind::BulkRnaseq
    };
    let organism = reference::selection_name(&selection, single_cell)?;
    find::validate(&mut selection, single_cell)?;
    experiments::normalise(&mut selection, kind == GuidedKind::BulkRnaseq)?;
    let atac = groups
        .as_ref()
        .map(|(groups, needs_confirmation, _)| {
            atac_samples::assign(&selection.samples, groups, !needs_confirmation)
        })
        .transpose()?;
    guided::create_prepared(
        kind,
        language.unwrap_or(GuidedLanguage::R),
        parent,
        name,
        |data| {
            let inputs = link(data, &selection, single_cell, atac.as_deref())?;
            let card = QuickCard {
                sources: inputs.iter().map(|file| file.source.clone()).collect(),
                organism: Some(sandhill_proto::Known::found(organism)),
                ..QuickCard::default()
            };
            Ok((
                inputs,
                card,
                Some(GuidedReads {
                    selection,
                    reference: None,
                    tools: Vec::new(),
                    counts: None,
                    pipeline: None,
                    compare_in_report: false,
                    fastq_checksum_issues: Default::default(),
                    atac: atac.map(|rows| {
                        let (pending, chip) = groups
                            .map(|(_, pending, chip)| (pending, chip))
                            .unwrap_or_default();
                        record_groups(rows, pending, chip)
                    }),
                    counted_in: None,
                    made: Vec::new(),
                }),
            ))
        },
    )
}

/// The reads came for a plan: linked as Start an Analysis links them, the
/// Your reads step done, the plan's differences recorded, the plan kept
/// (`docs/design/done/experiment-design-plan.md`, section 6). An ATAC-seq
/// plan's groups and replicates come from its samples list; Your reads
/// asks to confirm them only when a sample isn't named as planned. A
/// ChIP-seq, CUT&RUN or CUT&Tag plan's libraries come from its samples
/// list too, each with its group, replicate, antibody and control, and
/// the method, the target and the spike-in from its answers (phase 5 of
/// `docs/design/chip-cut-plan.md`).
pub(crate) fn attach_plan(project: &Path, mut selection: ReadsSelection) -> Result<GuidedAnalysis> {
    let _record = guided::record_lock(project)?;
    let mut analysis = guided::read(project)?;
    ensure!(
        analysis.waits_for_reads(),
        "This analysis already has its reads or a count table."
    );
    let answers = analysis
        .design
        .as_ref()
        .and_then(|design| design.answers.clone())
        .context("Fill in Experiment design first.")?;
    ensure!(
        answers.rna != Some(sandhill_proto::DesignRna::Small),
        "Sandhill can’t analyse small RNA yet: the plan and its sheet are kept, and the reads aren’t counted here."
    );
    let atac = analysis.kind == GuidedKind::BulkAtacseq;
    let organism = reference::selection_name(&selection, false)?;
    find::validate(&mut selection, false)?;
    // A plan is one experiment's: its reads have none (Into the Plan… is
    // phase 3 of `docs/design/experiment-groups-plan.md`).
    experiments::normalise(&mut selection, false)?;
    let chip = if analysis.kind == GuidedKind::ChipCut {
        Some(plan_chip(&answers, &mut selection)?)
    } else {
        None
    };
    let data = project.join("data");
    ensure!(
        fs::symlink_metadata(&data)?.is_dir(),
        "The analysis data folder has moved."
    );
    let (groups, choice) = match chip {
        Some((rows, confirm, choice)) => (Some((rows, confirm)), Some(choice)),
        None if atac => (Some(plan_groups(&answers, &selection)?), None),
        None => (None, None),
    };
    let rows = groups
        .as_ref()
        .map(|(groups, confirm)| atac_samples::assign(&selection.samples, groups, !confirm))
        .transpose()?;
    let suggestions = analysis
        .design
        .as_ref()
        .map(|design| design.suggestions.clone())
        .unwrap_or_default();
    let sequenced = super::design::sequenced(
        &answers,
        &selection.samples,
        super::design::measure_length(&selection.samples),
    );
    let compared = super::design::compare_reads(&answers, &suggestions, &sequenced);
    analysis.inputs = link(&data, &selection, false, rows.as_deref())?;
    let confirm = groups.as_ref().is_some_and(|(_, confirm)| *confirm);
    analysis.reads = Some(GuidedReads {
        selection,
        reference: None,
        tools: Vec::new(),
        counts: None,
        pipeline: None,
        compare_in_report: false,
        fastq_checksum_issues: Default::default(),
        atac: rows.map(|rows| record_groups(rows, confirm, choice)),
        counted_in: None,
        made: Vec::new(),
    });
    if let Some(step) = analysis
        .steps
        .iter_mut()
        .find(|step| step.id == sandhill_proto::GuidedStepId::Reads)
    {
        if !confirm {
            step.status = sandhill_proto::GuidedStatus::Done;
        }
        step.outputs = vec![sandhill_proto::READS_SHEET.into()];
    }
    if let Some(design) = analysis.design.as_mut() {
        design.compared = compared;
        design.sequenced = Some(sequenced);
    }
    // The plan's target set its steps; Your reads' choice now does.
    let order = analysis.step_order();
    analysis.steps.retain(|step| order.contains(&step.id));
    analysis.add_missing_steps();
    let design = analysis.design.as_deref().cloned();
    if let Some(design) = &design
        && let Some(step) = analysis
            .steps
            .iter_mut()
            .find(|step| step.id == sandhill_proto::GuidedStepId::Design)
        && step.methods.is_some()
    {
        let advice = super::design::advise(&answers);
        step.methods = Some(super::design::methods_with_reads(&answers, &advice, design));
    }
    guided::save_record(project, &analysis)?;
    if let Some(design) = &design {
        super::design::write_as_sequenced(project, &answers, design, None)?;
    }
    let mut card = folder::card(project)?;
    card.organism = Some(sandhill_proto::Known::found(organism));
    card.sources = analysis
        .inputs
        .iter()
        .map(|file| file.source.clone())
        .collect();
    folder::save_card(project, &card)?;
    Ok(analysis)
}

/// A ChIP-seq, CUT&RUN or CUT&Tag plan's rows for the reads that came,
/// as Your reads reads them from the plan's samples list (or guesses them
/// without one), the files its guesses leave out unticked; whether Your
/// reads asks to confirm them (some library isn't named as planned); and
/// the method, antibody, target and spike-in from the plan.
fn plan_chip(
    answers: &sandhill_proto::DesignAnswers,
    selection: &mut ReadsSelection,
) -> Result<(Vec<AtacAssignment>, bool, ChipChoice)> {
    let plan = answers
        .chip
        .as_ref()
        .context("Fill in Experiment design first.")?;
    let method = plan.decided().context(
        "Choose a method in Experiment design first: each asks the facility for different reads.",
    )?;
    let suggestion = chip_samples::suggest(
        &selection.samples,
        selection.sample_sheet.as_deref(),
        method,
        Some(plan.antibody()),
    )?;
    for sample in &mut selection.samples {
        if suggestion
            .unticked
            .iter()
            .any(|(name, _)| *name == sample.name)
        {
            sample.included = false;
        }
    }
    let included: Vec<&str> = selection
        .samples
        .iter()
        .filter(|s| s.included)
        .map(|s| s.name.as_str())
        .collect();
    let planned = super::design::planned_names(answers);
    let named = !included.is_empty()
        && included
            .iter()
            .all(|name| planned.iter().any(|p| p.eq_ignore_ascii_case(name)));
    let rows = suggestion
        .assignments
        .into_iter()
        .filter(|row| included.contains(&row.sample.as_str()))
        .collect();
    let spike_in = if method == sandhill_proto::ChipMethod::CutRun
        && plan.across == Some(sandhill_proto::ChipAcross::Yes)
    {
        sandhill_proto::ChipSpikeIn::EColi
    } else {
        sandhill_proto::ChipSpikeIn::None
    };
    let choice = ChipChoice {
        method,
        antibody: plan.antibody().to_owned(),
        target: plan.target(),
        spike_in,
    };
    // Named as planned and read from the plan's list: nothing to confirm.
    Ok((rows, !(named && selection.sample_sheet.is_some()), choice))
}

/// An ATAC-seq plan's groups and replicates for the reads that came: each
/// sample named as planned gets its planned group and replicate; the
/// others are guessed from their names, and Your reads then asks to
/// confirm them all (true).
fn plan_groups(
    answers: &sandhill_proto::DesignAnswers,
    selection: &ReadsSelection,
) -> Result<(Vec<AtacAssignment>, bool)> {
    let names = sandhill_proto::design_sample_names(&answers.groups, false);
    let planned: Vec<(String, String, u32)> = answers
        .groups
        .iter()
        .zip(names)
        .flat_map(|(group, names)| {
            names
                .into_iter()
                .enumerate()
                .map(move |(ix, name)| (name, group.name.trim().to_owned(), ix as u32 + 1))
        })
        .collect();
    let included: Vec<&sandhill_proto::ReadsSample> =
        selection.samples.iter().filter(|s| s.included).collect();
    let from_plan = |name: &str| {
        planned
            .iter()
            .find(|(planned, _, _)| planned.eq_ignore_ascii_case(name))
    };
    if included.iter().all(|s| from_plan(&s.name).is_some()) {
        let rows = included
            .iter()
            .filter_map(|s| {
                from_plan(&s.name).map(|(_, group, replicate)| AtacAssignment {
                    sample: s.name.clone(),
                    group: group.clone(),
                    replicate: *replicate,
                    ..AtacAssignment::default()
                })
            })
            .collect();
        return Ok((rows, false));
    }
    Ok((atac_samples::suggest(&selection.samples, None)?, true))
}

pub(crate) fn save_selection(project: &Path, selection: ReadsSelection) -> Result<GuidedAnalysis> {
    save_selection_with_groups(project, selection, None)
}

pub(crate) fn save_atac_selection(
    project: &Path,
    selection: ReadsSelection,
    groups: Vec<AtacAssignment>,
    chip: Option<ChipChoice>,
) -> Result<GuidedAnalysis> {
    save_selection_with_groups(project, selection, Some((groups, chip)))
}

fn save_selection_with_groups(
    project: &Path,
    mut selection: ReadsSelection,
    groups: Option<(Vec<AtacAssignment>, Option<ChipChoice>)>,
) -> Result<GuidedAnalysis> {
    let _lease = run::try_project_lock(project)?;
    let _record = guided::record_lock(project)?;
    let mut analysis = guided::read(project)?;
    ensure!(
        analysis.kind.peaks() == groups.is_some(),
        "Use the sample table for this analysis's kind. ATAC-seq needs groups and replicates."
    );
    ensure!(
        (analysis.kind == GuidedKind::ChipCut)
            == groups.as_ref().is_some_and(|(_, chip)| chip.is_some()),
        "Use the sample table for this analysis's kind: ChIP-seq needs its antibody and controls."
    );
    let (groups, chip) = match groups {
        Some((groups, chip)) => (Some(groups), chip),
        None => (None, None),
    };
    let single_cell = analysis.kind == GuidedKind::SingleCell;
    let reads = analysis
        .reads
        .as_mut()
        .context("This analysis doesn't start from FASTQ.")?;
    let replace = run::has_work(project) && run::can_edit_selection(project)?;
    // Either way's start fixes the samples: the full pipeline's too, so a
    // second count reads the same samples and the counts input stays.
    ensure!(
        replace
            || (reads.reference.is_none()
                && reads.pipeline.is_none()
                && !run::has_work(project)
                && !pipeline::has_work(project)),
        "The samples are fixed after counting starts."
    );
    let organism = reference::selection_name(&selection, single_cell)?;
    find::validate(&mut selection, single_cell)?;
    // Only a Bulk RNA-seq analysis made from data splits into experiments.
    let planned = analysis
        .design
        .as_ref()
        .is_some_and(|design| design.start == sandhill_proto::DesignStart::Planned);
    experiments::normalise(
        &mut selection,
        analysis.kind == GuidedKind::BulkRnaseq && !planned,
    )?;
    let atac = groups
        .as_deref()
        .map(|groups| atac_samples::assign(&selection.samples, groups, true))
        .transpose()?;
    let data = project.join("data");
    ensure!(
        fs::symlink_metadata(&data)?.is_dir(),
        "The analysis data folder has moved."
    );
    let sheet = data.join("reads.csv");
    let former = fs::read(&sheet)?;
    let linked = link(&data, &selection, single_cell, atac.as_deref())?;
    let old = std::mem::replace(&mut analysis.inputs, linked);
    reads.selection = selection;
    reads.atac = atac.map(|rows| record_groups(rows, false, chip));
    if groups.is_some()
        && let Some(step) = analysis
            .steps
            .iter_mut()
            .find(|step| step.id == sandhill_proto::GuidedStepId::Reads)
    {
        step.status = sandhill_proto::GuidedStatus::Done;
    }
    if replace {
        reads.reference = None;
        reads.tools.clear();
    }
    // What the antibody is against sets the steps: Motifs only for a
    // transcription factor (Q981). Changing it here reshapes them.
    let order = analysis.step_order();
    analysis.steps.retain(|step| order.contains(&step.id));
    analysis.add_missing_steps();
    if let Err(error) = guided::save_record(project, &analysis) {
        let _ = crate::files::write_atomic(&sheet, &former);
        for input in analysis.inputs {
            if let Ok(Some(path)) = guided::input_link(project, &input) {
                let _ = fs::remove_file(path);
            }
        }
        return Err(error);
    }
    for input in old {
        if let Ok(Some(path)) = guided::input_link(project, &input) {
            let _ = fs::remove_file(path);
        }
    }
    if replace {
        run::reset_selection(project)?;
    }
    let mut card = folder::card(project)?;
    card.organism = Some(sandhill_proto::Known::found(organism));
    card.sources = analysis
        .inputs
        .iter()
        .map(|file| file.source.clone())
        .collect();
    folder::save_card(project, &card)?;
    Ok(analysis)
}

fn record_groups(
    rows: Vec<AtacSample>,
    needs_confirmation: bool,
    chip: Option<ChipChoice>,
) -> Box<AtacReadGroups> {
    Box::new(AtacReadGroups {
        assignments: rows.into_iter().map(|row| row.assignment).collect(),
        needs_confirmation,
        chip,
    })
}

fn link(
    data: &Path,
    selection: &ReadsSelection,
    single_cell: bool,
    atac: Option<&[AtacSample]>,
) -> Result<Vec<GuidedInput>> {
    let group = uuid::Uuid::new_v4().simple().to_string();
    let reads = data.join("reads");
    if !reads.exists() {
        fs::create_dir(&reads)?;
    }
    ensure!(
        fs::symlink_metadata(&reads)?.is_dir(),
        "The analysis reads folder has moved."
    );
    let chip = atac.is_some_and(|rows| {
        rows.iter()
            .any(|row| row.assignment.is_control() || row.assignment.antibody.is_some())
    });
    let mut sheet = String::from(if chip {
        "sample,fastq_1,fastq_2,replicate,antibody,control,control_replicate\n"
    } else if atac.is_some() {
        "sample,fastq_1,fastq_2,replicate\n"
    } else if single_cell {
        "sample,fastq_1,fastq_2,expected_cells\n"
    } else {
        "sample,fastq_1,fastq_2,strandedness\n"
    });
    let mut files = Vec::new();
    let result = (|| {
        for (i, sample) in selection.samples.iter().filter(|s| s.included).enumerate() {
            for (lane, row) in sample.lanes.iter().enumerate() {
                let mut paths = [String::new(), String::new()];
                for (mate, file) in row.files().enumerate() {
                    let extension = find::extension(&file.path).context("Choose a FASTQ file.")?;
                    let name = format!(
                        "{group}-{}-{}_R{}{extension}",
                        sample.name,
                        lane + 1,
                        mate + 1
                    );
                    symlink(Path::new(&file.path).canonicalize()?, reads.join(&name))?;
                    let path = format!("data/reads/{name}");
                    paths[mate] = path.clone();
                    files.push(GuidedInput {
                        role: GuidedInputRole::Fastq,
                        file: path,
                        source: file.path.clone(),
                        bytes: Some(file.bytes),
                        sha256: String::new(),
                        downloaded: None,
                        sample: Some(sample.name.clone()),
                    });
                }
                // Relative to the sheet, so a project can move.
                let [r1, r2] =
                    paths.map(|p| find::csv_field(p.strip_prefix("data/").unwrap_or(&p)));
                let value = if let Some(atac) = atac {
                    atac[i].pipeline_replicate.to_string()
                } else if single_cell {
                    sample
                        .expected_cells
                        .map(|n| n.to_string())
                        .unwrap_or_default()
                } else {
                    "auto".into()
                };
                let name =
                    atac.map_or(sample.name.as_str(), |rows| rows[i].pipeline_group.as_str());
                if chip && let Some(rows) = atac {
                    let row = &rows[i];
                    let control = row.assignment.control.as_ref().and_then(|control| {
                        rows.iter()
                            .find(|other| other.assignment.sample == *control)
                    });
                    let antibody = row.assignment.antibody.as_deref().unwrap_or_default();
                    let (control, number) = control.map_or((String::new(), String::new()), |c| {
                        (c.pipeline_group.clone(), c.pipeline_replicate.to_string())
                    });
                    writeln!(
                        sheet,
                        "{name},{r1},{r2},{value},{},{},{number}",
                        find::csv_field(antibody),
                        find::csv_field(&control)
                    )?;
                } else {
                    writeln!(sheet, "{name},{r1},{r2},{value}")?;
                }
            }
        }
        if let Some(path) = &selection.sample_sheet {
            let source = folder::table_path(path)?.canonicalize()?;
            let name = source
                .file_name()
                .and_then(|s| s.to_str())
                .context("The sample sheet needs a name.")?;
            let link = format!("{group}-{name}");
            let hash = guided::file_sha256(&source)?;
            symlink(&source, reads.join(&link))?;
            files.push(GuidedInput {
                role: GuidedInputRole::SampleSheet,
                file: format!("data/reads/{link}"),
                bytes: Some(fs::metadata(&source)?.len()),
                source: source.to_string_lossy().into_owned(),
                sha256: hash,
                downloaded: None,
                sample: None,
            });
        }
        crate::files::write_atomic(&data.join("reads.csv"), sheet.as_bytes())
    })();
    if let Err(err) = result {
        if let Some(project) = data.parent() {
            for file in files {
                let _ = fs::remove_file(project.join(file.file));
            }
        }
        return Err(err);
    }
    Ok(files)
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) struct Sample {
    name: String,
    lanes: Vec<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sample_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    kit: Option<sandhill_proto::ReadsKit>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    expected_cells: Option<u32>,
}

impl Sample {
    fn sample_name(&self) -> &str {
        self.sample_name.as_deref().unwrap_or(&self.name)
    }
}

pub(super) fn samples(project: &Path, analysis: &GuidedAnalysis) -> Result<Vec<Sample>> {
    let selection = &analysis
        .reads
        .as_ref()
        .context("This analysis doesn't start from FASTQ.")?
        .selection;
    let mut by_sample = HashMap::<&str, Vec<String>>::new();
    for input in analysis
        .inputs
        .iter()
        .filter(|input| input.role == GuidedInputRole::Fastq)
    {
        let sample = input
            .sample
            .as_deref()
            .context("Read file without a sample.")?;
        let at = guided::input_link(project, input)?
            .context("A read input must be linked in data/reads.")?;
        ensure!(
            at.parent() == Some(project.join("data/reads").as_path()),
            "A read input is outside data/reads."
        );
        by_sample
            .entry(sample)
            .or_default()
            .push(input.file.clone());
    }
    selection
        .samples
        .iter()
        .filter(|sample| sample.included)
        .map(|sample| {
            ensure!(
                sample.name == find::sample_name(&sample.name) && sample.name.len() <= 100,
                "A name in Your reads is invalid."
            );
            let mut paths = by_sample
                .remove(sample.name.as_str())
                .unwrap_or_default()
                .into_iter();
            let lanes = sample
                .lanes
                .iter()
                .map(|lane| {
                    (0..lane.files().count())
                        .map(|_| {
                            paths
                                .next()
                                .context("A read input is missing from the analysis record.")
                        })
                        .collect::<Result<Vec<_>>>()
                })
                .collect::<Result<Vec<_>>>()?;
            ensure!(
                paths.next().is_none() && !sample.lanes.is_empty(),
                "The read inputs don't match Your reads."
            );
            Ok(Sample {
                name: sample.name.clone(),
                sample_name: sample.sample_name.clone(),
                lanes,
                kit: sample.kit,
                expected_cells: sample.expected_cells,
            })
        })
        .collect()
}
