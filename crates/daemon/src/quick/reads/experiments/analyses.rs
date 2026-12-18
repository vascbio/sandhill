//! A run of several experiments' last step, Experiments
//! (`docs/design/experiment-groups-plan.md`, sections 3.4 and 5): one
//! Bulk RNA-seq analysis made for each experiment beside the run, from its
//! own samples' counted results, so it stands alone when the run is moved
//! or deleted; Move to… and Rename…; and the made analysis's reads steps,
//! done in the run and read-only there.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail, ensure};
use sandhill_proto::{
    CountedIn, GuideChangeRow, GuideHistory, GuidedAnalysis, GuidedInput, GuidedInputRole,
    GuidedKind, GuidedLanguage, GuidedPipeline, GuidedReads, GuidedStatus, GuidedStepId,
    MadeExperiment, PIPELINE_COUNTS, PIPELINE_MULTIQC, PIPELINE_RESULTS, QuickCard, QuickFactor,
    READS_SCRIPT, READS_SHEET, ReadsExperiment, ReadsExperiments, ReadsQuality, ReadsRoute,
    ReadsRunState, ReadsSampleProgress, ReadsSampleStage, ReadsSelection, ReadsStage,
};

use super::{adding, alike};
use crate::quick::{folder, guided};

use super::super::pipeline::quality as pipeline_quality;
use super::super::{counts, find, run, summary};

/// The tables an experiment's adding up makes, copied into its analysis.
const TABLES: [&str; 3] = ["gene_counts.tsv", "gene_tpm.tsv", "gene_lengths.tsv"];
/// The full pipeline's record of its software and parameters, which its
/// Methods name.
const PIPELINE_INFO: &str = "results/pipeline/pipeline_info";
/// Words for a sample in no experiment, in History.
const NONE: &str = "Not in an experiment";

/// Where a made analysis keeps the tables of the way whose counts it was
/// made from, beside that way's own: its table is that way's table.
fn tables_folder(route: ReadsRoute) -> &'static str {
    match route {
        ReadsRoute::Pipeline => PIPELINE_RESULTS,
        ReadsRoute::Quick | ReadsRoute::SingleCell => "results/reads",
    }
}

/// The made analysis's own list of samples for its adding-up script.
fn own_list(route: ReadsRoute) -> String {
    format!("{}/{}", tables_folder(route), adding::LIST)
}

/// The run's reads record, once it holds several experiments.
fn run_reads(analysis: &GuidedAnalysis) -> Result<&GuidedReads> {
    let reads = analysis
        .reads
        .as_ref()
        .context("This analysis doesn't start from FASTQ.")?;
    ensure!(
        analysis.splits_experiments(),
        "This analysis holds one experiment."
    );
    Ok(reads)
}

/// The run's counted samples, by its names, in its table's order; none
/// before counting ends.
fn counted_names(run: &Path, analysis: &GuidedAnalysis) -> Vec<String> {
    counts::in_use(analysis)
        .and_then(|route| adding::table_samples(&run.join(adding::run_table(route))).ok())
        .unwrap_or_default()
}

/// A made analysis is still where the run recorded it.
fn present(made: &MadeExperiment) -> bool {
    guided::read(Path::new(&made.project))
        .is_ok_and(|analysis| analysis.reads.and_then(|reads| reads.counted_in).is_some())
}

/// How many of a run's experiments' analyses are still there.
pub(crate) fn made_count(run: &GuidedAnalysis) -> usize {
    run.reads.as_ref().map_or(0, |reads| {
        reads.made.iter().filter(|made| present(made)).count()
    })
}

/// The folder name an experiment's analysis gets beside the run: the
/// experiment's name, with a number after it when that is taken.
fn folder_name(parent: &Path, experiment: &str) -> String {
    let mut name = experiment.to_owned();
    for n in 2.. {
        if parent.join(&name).symlink_metadata().is_err() {
            break;
        }
        name = format!("{experiment} {n}");
    }
    name
}

/// The names an experiment's samples get in its own analysis: the run's,
/// except one the run made unique (`ctrl_1.2` beside another experiment's
/// `ctrl_1`), which is plain again where no sample of the experiment has
/// that name (section 5). Run name to own name, for the changed ones.
fn own_names(selection: &ReadsSelection, samples: &[String]) -> BTreeMap<String, String> {
    let all: HashSet<String> = selection
        .samples
        .iter()
        .map(|s| s.name.to_ascii_lowercase())
        .collect();
    let mut used: HashSet<String> = samples.iter().map(|s| s.to_ascii_lowercase()).collect();
    let mut out = BTreeMap::new();
    for sample in samples {
        let plain = sample.rsplit_once('.').filter(|(base, n)| {
            n.parse::<u32>().is_ok_and(|n| n >= 2)
                && all.contains(&base.to_ascii_lowercase())
                && !used.contains(&base.to_ascii_lowercase())
        });
        if let Some((base, _)) = plain {
            used.insert(base.to_ascii_lowercase());
            out.insert(sample.clone(), base.to_owned());
        }
    }
    out
}

#[cfg(test)]
pub(crate) fn own_names_for_tests(
    selection: &ReadsSelection,
    samples: &[String],
) -> BTreeMap<String, String> {
    own_names(selection, samples)
}

/// One experiment's analysis as it should be now: its samples, by the
/// run's names and its own, and what it records of the run.
struct Plan {
    experiment: String,
    /// The run's names of its counted samples, in the run's order.
    samples: Vec<String>,
    /// Run name to own name, for the changed ones.
    own: BTreeMap<String, String>,
    selection: ReadsSelection,
    /// The run's FASTQ inputs of its samples.
    fastq: Vec<GuidedInput>,
    counted_in: CountedIn,
}

impl Plan {
    fn own<'a>(&'a self, run_name: &'a str) -> &'a str {
        self.own.get(run_name).map_or(run_name, String::as_str)
    }

    /// (run name, own name) of each sample.
    fn pairs(&self) -> impl Iterator<Item = (&str, &str)> {
        self.samples.iter().map(|s| (s.as_str(), self.own(s)))
    }
}

fn plan(
    run: &Path,
    analysis: &GuidedAnalysis,
    counted: &[String],
    experiment: &str,
) -> Result<Plan> {
    let reads = run_reads(analysis)?;
    let selection = &reads.selection;
    let samples: Vec<String> = selection
        .samples_of(experiment)
        .into_iter()
        .filter(|s| counted.iter().any(|c| c == s))
        .map(str::to_owned)
        .collect();
    ensure!(
        !samples.is_empty(),
        "None of {experiment}’s samples was counted."
    );
    let own = own_names(selection, &samples);
    let rows = selection
        .samples
        .iter()
        .filter(|row| row.included && samples.contains(&row.name))
        .map(|row| {
            let mut row = row.clone();
            if let Some(plain) = own.get(&row.name) {
                row.name.clone_from(plain);
            }
            row.experiment = None;
            row
        })
        .collect();
    let fastq = analysis
        .inputs
        .iter()
        .filter(|input| {
            input.role == GuidedInputRole::Fastq
                && input
                    .sample
                    .as_deref()
                    .is_some_and(|s| samples.iter().any(|x| x == s))
        })
        .cloned()
        .collect();
    let experiments_counted: HashSet<&str> = counted
        .iter()
        .filter_map(|s| selection.experiment_of(s))
        .collect();
    let counted_in = CountedIn {
        run: run.to_string_lossy().into_owned(),
        run_name: analysis.name.clone(),
        experiment: experiment.to_owned(),
        other_samples: counted.len() - samples.len(),
        other_experiments: experiments_counted.len().saturating_sub(1),
        run_names: own
            .iter()
            .map(|(run_name, plain)| (plain.clone(), run_name.clone()))
            .collect(),
    };
    Ok(Plan {
        experiment: experiment.to_owned(),
        samples,
        own,
        selection: ReadsSelection {
            organism: selection.organism,
            reference: selection.reference.clone(),
            samples: rows,
            sample_sheet: None,
        },
        fastq,
        counted_in,
    })
}

/// The Experiments step: each experiment, the two lines' facts and the
/// analyses made.
pub(crate) fn state(run: &Path) -> Result<ReadsExperiments> {
    let analysis = guided::read(run)?;
    let reads = run_reads(&analysis)?;
    let selection = &reads.selection;
    let route = counts::in_use(&analysis);
    let counted = counted_names(run, &analysis);
    let is_counted = |s: &str| route.is_none() || counted.iter().any(|c| c == s);
    let parent = run
        .parent()
        .context("No parent folder for this analysis.")?;
    let current = route
        .and_then(|route| adding::all_current(run, route).ok())
        .unwrap_or_default();
    let card = folder::card(run).ok();
    let factor = card
        .as_ref()
        .and_then(|card| card.factors.as_ref())
        .and_then(|factors| factors.value.first());
    let experiments = selection
        .experiments()
        .into_iter()
        .map(|name| {
            let samples: Vec<String> = selection
                .samples_of(name)
                .into_iter()
                .filter(|s| is_counted(s))
                .map(str::to_owned)
                .collect();
            let made = reads.made.iter().find(|made| made.experiment == name);
            let made_here = made.filter(|made| present(made));
            let groups = factor.and_then(|factor| {
                let levels: Vec<&str> = samples
                    .iter()
                    .filter_map(|s| {
                        factor
                            .assignments
                            .iter()
                            .find(|(sample, level)| sample == s && !level.is_empty())
                            .map(|(_, level)| level.as_str())
                    })
                    .collect();
                (levels.len() == samples.len() && !samples.is_empty())
                    .then(|| levels.iter().collect::<HashSet<_>>().len())
            });
            ReadsExperiment {
                name: name.to_owned(),
                added_up: current.get(name).copied().unwrap_or(false),
                analysis: made.map(|made| made.project.clone()),
                analysis_missing: made.is_some() && made_here.is_none(),
                folder_name: made_here
                    .and_then(|made| {
                        Path::new(&made.project)
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                    })
                    .unwrap_or_else(|| folder_name(parent, name)),
                groups,
                samples,
            }
        })
        .collect();
    let outside = selection
        .samples
        .iter()
        .filter(|row| row.included && row.experiment.is_none() && is_counted(&row.name))
        .map(|row| row.name.clone())
        .collect();
    let compared = route.and_then(|route| {
        let (samples, values) = alike::log_cpm(&run.join(adding::run_table(route))).ok()?;
        Some(alike::unlike(&samples, &values, selection))
    });
    Ok(ReadsExperiments {
        experiments,
        outside,
        compared: compared.is_some(),
        unlike: compared.unwrap_or_default(),
        parent: parent.to_string_lossy().into_owned(),
    })
}

/// A made analysis's counting is the run's, done: what Count the reads
/// shows of it, from its own copies of the samples' results.
pub(crate) fn made_state(
    project: &Path,
    analysis: &GuidedAnalysis,
    counted_in: &CountedIn,
) -> Result<ReadsRunState> {
    let done = |name: String, reads, percent, library_type| ReadsSampleProgress {
        stage: ReadsSampleStage::Done,
        message: None,
        reads,
        percent_counted: percent,
        library_type,
        cells: None,
        name,
    };
    let route = counts::in_use(analysis).unwrap_or(ReadsRoute::Quick);
    let rows: Vec<ReadsSampleProgress> = match route {
        // The full pipeline's: the reads given to it and the share STAR
        // aligned to one place, from its own measurements.
        ReadsRoute::Pipeline => pipeline_quality::saved(project)
            .map(|quality| {
                quality
                    .samples
                    .into_iter()
                    .map(|row| {
                        done(
                            row.sample,
                            row.reads.or(row.kept),
                            row.percent_aligned,
                            row.library_type,
                        )
                    })
                    .collect()
            })
            .unwrap_or_default(),
        ReadsRoute::Quick | ReadsRoute::SingleCell => super::super::samples(project, analysis)?
            .into_iter()
            .map(|sample| {
                let info =
                    summary::salmon_info(&run::destination(project, &sample.name).join("salmon"));
                done(
                    sample.name,
                    info.num_processed,
                    info.percent_mapped,
                    info.library_type(),
                )
            })
            .collect(),
    };
    let table = counts::file(route);
    let counts = project.join(table).is_file();
    let multiqc = match route {
        ReadsRoute::Pipeline => PIPELINE_MULTIQC,
        ReadsRoute::Quick | ReadsRoute::SingleCell => summary::MULTIQC,
    };
    Ok(ReadsRunState {
        stage: ReadsStage::Done,
        completed_samples: rows.len(),
        assignment_samples: if counts {
            adding::table_samples(&project.join(table))?
        } else {
            rows.iter().map(|row| row.name.clone()).collect()
        },
        samples: rows,
        counts: counts.then(|| table.into()),
        counts_in_use: counts,
        multiqc_report: project.join(multiqc).is_file().then(|| multiqc.into()),
        counted_in: Some(counted_in.run_name.clone()),
        run_folder: guided::read(Path::new(&counted_in.run))
            .is_ok()
            .then(|| counted_in.run.clone()),
        ..ReadsRunState::default()
    })
}

/// The Methods' sentence of an experiment's analysis made from a run
/// (section 5).
pub(crate) fn methods_sentence(counted_in: &CountedIn) -> String {
    let samples = counted_in.other_samples;
    let experiments = counted_in.other_experiments;
    format!(
        "These samples were counted in one run with {samples} {} of {experiments} other {}; each sample was counted on its own, and the gene counts were added up from this experiment’s samples only.",
        if samples == 1 { "sample" } else { "samples" },
        if experiments == 1 {
            "experiment"
        } else {
            "experiments"
        }
    )
}

/// A made analysis keeps the counts it was made with: counting, cleaning
/// up and the other way of counting are the run's.
pub(crate) fn refuse_made(project: &Path) -> Result<()> {
    let analysis = guided::read(project)?;
    if let Some(counted_in) = analysis
        .reads
        .as_ref()
        .and_then(|reads| reads.counted_in.as_deref())
    {
        bail!(
            "These samples were counted in {}; this analysis keeps the counts it was made with. Count again there.",
            counted_in.run_name
        );
    }
    Ok(())
}

/// The run is not counting: its record, how its experiments are added up
/// and the way whose counts it uses (the quick count's or the full
/// pipeline's).
fn ready(
    run: &Path,
) -> Result<(
    super::super::FileLock,
    GuidedAnalysis,
    adding::Settings,
    ReadsRoute,
)> {
    let lease = run::try_project_lock(run).map_err(|_| {
        anyhow!("The run is counting. The experiments’ analyses wait until it ends.")
    })?;
    let analysis = guided::read(run)?;
    run_reads(&analysis)?;
    let route = counts::in_use(&analysis)
        .context("Each experiment’s analysis is made once the reads are counted.")?;
    adding::add_up(run, route, None)?;
    let settings = adding::settings(run, route)?;
    Ok((lease, analysis, settings, route))
}

/// Make the Analyses, and Make Again for one whose folder is gone: the
/// folders made, each to be trusted.
pub(crate) fn make(run: &Path, names: &[String]) -> Result<Vec<PathBuf>> {
    let (_lease, analysis, settings, route) = ready(run)?;
    let reads = run_reads(&analysis)?;
    let counted = counted_names(run, &analysis);
    let mut made = Vec::new();
    for asked in names {
        let experiment = reads
            .selection
            .experiments()
            .into_iter()
            .find(|e| e.eq_ignore_ascii_case(asked.trim()))
            .with_context(|| format!("{asked} isn’t an experiment of this run."))?
            .to_owned();
        if reads
            .made
            .iter()
            .any(|m| m.experiment == experiment && present(m))
        {
            continue;
        }
        let plan = plan(run, &analysis, &counted, &experiment)?;
        made.push((
            experiment,
            new_analysis(run, &analysis, &settings, &plan, route)?,
        ));
    }
    let _record = guided::record_lock(run)?;
    let mut analysis = guided::read(run)?;
    let reads = analysis
        .reads
        .as_mut()
        .context("This analysis doesn't start from FASTQ.")?;
    for (experiment, at) in &made {
        reads.made.retain(|m| m.experiment != *experiment);
        reads.made.push(MadeExperiment {
            experiment: experiment.clone(),
            project: at.to_string_lossy().into_owned(),
        });
    }
    experiments_step(&mut analysis, &counted);
    guided::save_record(run, &analysis)?;
    Ok(made.into_iter().map(|(_, at)| at).collect())
}

/// The run's Experiments step: done once every experiment with a counted
/// sample has its analysis.
fn experiments_step(analysis: &mut GuidedAnalysis, counted: &[String]) {
    let Some(reads) = analysis.reads.as_ref() else {
        return;
    };
    let selection = &reads.selection;
    let wanted: Vec<&str> = selection
        .experiments()
        .into_iter()
        .filter(|e| {
            selection
                .samples_of(e)
                .iter()
                .any(|s| counted.iter().any(|c| c == s))
        })
        .collect();
    let made = wanted
        .iter()
        .filter(|e| reads.made.iter().any(|m| m.experiment == **e && present(m)))
        .count();
    let (status, sentence) = if made == wanted.len() && made > 0 {
        (
            GuidedStatus::Done,
            format!(
                "{made} {} made",
                if made == 1 { "analysis" } else { "analyses" }
            ),
        )
    } else {
        (
            GuidedStatus::NotRun,
            format!("{} samples in {} experiments", counted.len(), wanted.len()),
        )
    };
    if let Some(step) = analysis
        .steps
        .iter_mut()
        .find(|step| step.id == GuidedStepId::Experiments)
    {
        step.status = status;
        step.sentence = Some(sentence);
    }
}

/// The run's card's groups, kept for the experiment's samples, under
/// their own names; a refreshed analysis keeps the groups set in its own
/// Your samples.
fn own_card(run_card: &QuickCard, mine: Option<QuickCard>, plan: &Plan) -> QuickCard {
    let owned = |sample: &str| -> Option<String> {
        plan.pairs()
            .find(|(run_name, _)| *run_name == sample)
            .map(|(_, own)| own.to_owned())
    };
    let from_run: Vec<QuickFactor> = run_card
        .factors
        .as_ref()
        .map(|factors| {
            factors
                .value
                .iter()
                .map(|factor| {
                    QuickFactor::from_pairs(
                        factor.name.clone(),
                        factor
                            .assignments
                            .iter()
                            .filter_map(|(sample, level)| Some((owned(sample)?, level.clone())))
                            .collect(),
                    )
                })
                .filter(|factor| !factor.assignments.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let names: HashSet<&str> = plan.pairs().map(|(_, own)| own).collect();
    let mut card = mine.unwrap_or_else(|| QuickCard {
        organism: run_card.organism.clone(),
        ..QuickCard::default()
    });
    let factors = match card.factors.take() {
        Some(mut kept) => {
            for factor in &mut kept.value {
                let mut pairs: Vec<(String, String)> = factor
                    .assignments
                    .iter()
                    .filter(|(sample, _)| names.contains(sample.as_str()))
                    .cloned()
                    .collect();
                if let Some(run_factor) = from_run.iter().find(|f| f.name == factor.name) {
                    for pair in &run_factor.assignments {
                        if !pairs.iter().any(|(sample, _)| *sample == pair.0) {
                            pairs.push(pair.clone());
                        }
                    }
                }
                *factor = QuickFactor::from_pairs(factor.name.clone(), pairs);
            }
            Some(kept)
        }
        None if !from_run.is_empty() => Some(sandhill_proto::Known::found(from_run)),
        None => None,
    };
    card.factors = factors;
    card.sources = plan
        .fastq
        .iter()
        .map(|input| input.source.clone())
        .collect();
    card
}

/// Links the experiment's FASTQ into the analysis as the run linked them
/// (each link pointing where the run's points, so a disconnected disk
/// doesn't stop it), and writes its nf-core sheet.
fn link_reads(
    data: &Path,
    run: &Path,
    plan: &Plan,
    only: &HashSet<&str>,
) -> Result<Vec<GuidedInput>> {
    let reads = data.join("reads");
    fs::create_dir_all(&reads)?;
    let mut inputs = Vec::new();
    for input in &plan.fastq {
        let run_name = input.sample.as_deref().unwrap_or_default();
        let own = plan.own(run_name);
        if !only.contains(own) {
            continue;
        }
        let name = Path::new(&input.file)
            .file_name()
            .context("A read input has no name.")?;
        let target = fs::read_link(run.join(&input.file))
            .with_context(|| format!("{} isn’t linked in the run.", input.file))?;
        let at = reads.join(name);
        if at.symlink_metadata().is_ok() {
            fs::remove_file(&at)?;
        }
        symlink(target, &at)?;
        let mut input = input.clone();
        input.sample = Some(own.to_owned());
        inputs.push(input);
    }
    Ok(inputs)
}

/// The nf-core sheet of the analysis's own samples, as Start an Analysis
/// writes it.
fn write_sheet(project: &Path, selection: &ReadsSelection, inputs: &[GuidedInput]) -> Result<()> {
    let mut sheet = String::from("sample,fastq_1,fastq_2,strandedness\n");
    for sample in selection.samples.iter().filter(|s| s.included) {
        let mut files = inputs
            .iter()
            .filter(|i| {
                i.role == GuidedInputRole::Fastq && i.sample.as_deref() == Some(&sample.name)
            })
            .map(|i| i.file.strip_prefix("data/").unwrap_or(&i.file).to_owned());
        for lane in &sample.lanes {
            let mut paths = [String::new(), String::new()];
            for path in paths.iter_mut().take(lane.files().count()) {
                *path = files.next().context("A read input is missing.")?;
            }
            let [r1, r2] = paths.map(|p| find::csv_field(&p));
            sheet.push_str(&format!("{},{r1},{r2},auto\n", sample.name));
        }
    }
    crate::files::write_atomic(&project.join(READS_SHEET), sheet.as_bytes())
}

/// A sample's counted results under its own name: its Salmon results,
/// fastp's reports and its checksums, as Start Again copies them; the
/// trimmed reads, when kept, stay in the run.
fn copy_sample(from: &Path, to: &Path, run_name: &str, own: &str) -> Result<()> {
    ensure!(
        from.symlink_metadata().is_ok_and(|m| m.is_dir()),
        "{run_name}’s counted results aren’t in the run."
    );
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if kind.is_dir() {
            copy_sample(&entry.path(), &to.join(&name), run_name, own)?;
        } else if kind.is_file() && find::extension(&name).is_none() {
            let renamed = match name.strip_prefix(&format!("{run_name}-")) {
                Some(rest) if run_name != own => format!("{own}-{rest}"),
                _ => name,
            };
            fs::copy(entry.path(), to.join(renamed))?;
        }
    }
    Ok(())
}

/// A file of the run's, copied when it is there.
fn copy_if_there(from: &Path, to: &Path) -> Result<()> {
    if from.is_file() {
        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(from, to)?;
    }
    Ok(())
}

/// A folder of the run's with everything in it (links followed), except
/// alignments and coverage tracks, which stay in the run.
fn copy_folder(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name();
        let Ok(meta) = entry.path().metadata() else {
            continue;
        };
        let lower = name.to_string_lossy().to_ascii_lowercase();
        if [".bam", ".bai", ".csi", ".cram", ".crai", ".bigwig"]
            .iter()
            .any(|end| lower.ends_with(end))
        {
            continue;
        }
        if meta.is_dir() {
            copy_folder(&entry.path(), &to.join(&name))?;
        } else if meta.is_file() {
            fs::copy(entry.path(), to.join(&name))?;
        }
    }
    Ok(())
}

/// A sample's results from the full pipeline under its own name: its
/// Salmon folder and the measurements its Read quality reads (STAR's log,
/// Picard's, RSeQC's, Qualimap's and Trim Galore's); its alignments and
/// coverage tracks stay in the run.
fn copy_pipeline_sample(run: &Path, project: &Path, run_name: &str, own: &str) -> Result<()> {
    let salmon = run.join(pipeline_quality::salmon_folder(run_name));
    ensure!(
        salmon.join("quant.sf").is_file(),
        "{run_name}’s results from the full pipeline aren’t in the run."
    );
    let mine = project.join(pipeline_quality::salmon_folder(own));
    if mine.symlink_metadata().is_ok() {
        fs::remove_dir_all(&mine)?;
    }
    copy_folder(&salmon, &mine)?;
    for (from, to) in pipeline_quality::sample_files(run_name)
        .into_iter()
        .zip(pipeline_quality::sample_files(own))
    {
        copy_if_there(&run.join(from), &project.join(to))?;
    }
    Ok(())
}

/// Removes a sample's copied results of both ways, when it leaves an
/// experiment's analysis.
fn remove_sample(project: &Path, own: &str) -> Result<()> {
    let quick = run::destination(project, own);
    if quick.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        fs::remove_dir_all(quick)?;
    }
    let salmon = project.join(pipeline_quality::salmon_folder(own));
    if salmon.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        fs::remove_dir_all(salmon)?;
    }
    for file in pipeline_quality::sample_files(own) {
        let path = project.join(file);
        if path.symlink_metadata().is_ok_and(|m| m.is_file()) {
            fs::remove_file(path)?;
        }
    }
    let qualimap = project.join(format!("{PIPELINE_RESULTS}/star_salmon/qualimap/{own}"));
    if qualimap.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        fs::remove_dir_all(qualimap)?;
    }
    Ok(())
}

/// Whether each of the plan's samples is paired-end, by its own name,
/// from its read files.
fn paired(plan: &Plan) -> Vec<(String, bool)> {
    plan.pairs()
        .map(|(_, own)| {
            let paired =
                plan.selection.samples.iter().any(|row| {
                    row.name == own && row.lanes.iter().any(|lane| lane.read2.is_some())
                });
            (own.to_owned(), paired)
        })
        .collect()
}

/// A table with its samples' columns under their own names.
fn copy_table(from: &Path, to: &Path, own: &BTreeMap<String, String>) -> Result<()> {
    crate::files::write_atomic(to, renamed_table(from, own)?.as_bytes())
}

/// A table of the run's with its samples' columns under their names in
/// the experiment's analysis.
fn renamed_table(from: &Path, own: &BTreeMap<String, String>) -> Result<String> {
    let text =
        fs::read_to_string(from).with_context(|| format!("{} can't be read.", from.display()))?;
    let (header, rest) = text.split_once('\n').unwrap_or((&text, ""));
    let header = header
        .split('\t')
        .map(|column| own.get(column).map_or(column, String::as_str))
        .collect::<Vec<_>>()
        .join("\t");
    Ok(format!("{header}\n{rest}"))
}

/// The analysis's copies of the run's results, for the way whose counts
/// it is made from: its samples' counted results, its experiment's
/// tables, MultiQC's report of the run, the run's counting script (the
/// quick count's) or the pipeline's record of its software and
/// parameters, and its own adding-up script; then its own Read quality,
/// measured on its samples.
fn fill_results(
    run: &Path,
    project: &Path,
    analysis: &GuidedAnalysis,
    settings: &adding::Settings,
    plan: &Plan,
    route: ReadsRoute,
) -> Result<ReadsQuality> {
    for (run_name, own) in plan.pairs() {
        match route {
            ReadsRoute::Pipeline => copy_pipeline_sample(run, project, run_name, own)?,
            ReadsRoute::Quick | ReadsRoute::SingleCell => copy_sample(
                &run::destination(run, run_name),
                &run::destination(project, own),
                run_name,
                own,
            )?,
        }
    }
    let tables = adding::folder(run, &plan.experiment);
    let out = project.join(tables_folder(route));
    fs::create_dir_all(&out)?;
    for table in TABLES {
        if tables.join(table).is_file() {
            copy_table(&tables.join(table), &out.join(table), &plan.own)?;
        }
    }
    ensure!(
        project.join(counts::file(route)).is_file(),
        "{}’s counts weren’t added up.",
        plan.experiment
    );
    match route {
        ReadsRoute::Pipeline => {
            copy_if_there(&run.join(PIPELINE_MULTIQC), &project.join(PIPELINE_MULTIQC))?;
            if run.join(PIPELINE_INFO).is_dir() {
                copy_folder(&run.join(PIPELINE_INFO), &project.join(PIPELINE_INFO))?;
            }
        }
        ReadsRoute::Quick | ReadsRoute::SingleCell => {
            copy_if_there(&run.join(summary::MULTIQC), &project.join(summary::MULTIQC))?;
            copy_if_there(&run.join(READS_SCRIPT), &project.join(READS_SCRIPT))?;
        }
    }
    let own: Vec<(String, String)> = plan
        .pairs()
        .map(|(_, own)| (own.to_owned(), adding::quant_file(route, own)))
        .collect();
    let names: Vec<&str> = own.iter().map(|(name, _)| name.as_str()).collect();
    crate::files::write_atomic(
        &project.join(own_list(route)),
        adding::list(&own, &names).as_bytes(),
    )?;
    let script = project.join(adding::SCRIPT);
    crate::files::write_atomic(
        &script,
        adding::script(settings, ".", tables_folder(route)).as_bytes(),
    )?;
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755))?;
    crate::quick::run::write_templates(project)?;
    if route == ReadsRoute::Pipeline {
        fs::create_dir_all(project.join(".sandhill/pipeline"))?;
        return pipeline_quality::measure_samples(
            project,
            paired(plan),
            Some(&settings.annotation),
            Some(&settings.rscript),
        );
    }
    fs::create_dir_all(project.join(".sandhill/reads"))?;
    let samples = super::super::samples(project, analysis)?;
    let quality = summary::measure(
        project,
        &samples,
        Some(&settings.annotation),
        Some(&settings.rscript),
    )?;
    crate::files::write_atomic(
        &project.join(run::QUALITY),
        &serde_json::to_vec_pretty(&quality)?,
    )?;
    Ok(quality)
}

/// The made analysis's reads steps: done in the run, and its own Read
/// quality; History says where it was made from.
fn reads_steps(
    analysis: &mut GuidedAnalysis,
    plan: &Plan,
    quality: &ReadsQuality,
    change: Option<GuideChangeRow>,
    route: ReadsRoute,
) -> Result<()> {
    let n = plan.samples.len();
    let run_name = plan.counted_in.run_name.clone();
    for step in &mut analysis.steps {
        match step.id {
            GuidedStepId::Reads => {
                step.status = GuidedStatus::Done;
                step.sentence = Some(format!(
                    "{n} {} of {run_name}",
                    if n == 1 { "sample" } else { "samples" }
                ));
            }
            GuidedStepId::CountReads => {
                step.status = GuidedStatus::Done;
                step.outputs = vec![counts::file(route).into()];
                step.sentence = Some(format!("Counted in {run_name}"));
                step.history.push(GuideHistory {
                    at_ms: crate::journal::now_ms(),
                    elapsed_ms: None,
                    author: None,
                    changes: change.iter().cloned().collect(),
                    made_from: Some(run_name.clone()),
                });
            }
            _ => {}
        }
    }
    summary::record(analysis, quality)
}

/// The run's record of the full pipeline (its release, software and
/// reference, which the Methods name), for an analysis made from its
/// counts: its samples, by their names there.
fn pipeline_record(run: &GuidedAnalysis, plan: &Plan) -> Option<Box<GuidedPipeline>> {
    let mut record = run.reads.as_ref()?.pipeline.clone()?;
    record.samples = plan.pairs().map(|(_, own)| own.to_owned()).collect();
    record.counts = Some(PIPELINE_COUNTS.into());
    Some(record)
}

/// A new analysis for the experiment, beside the run.
fn new_analysis(
    run: &Path,
    analysis: &GuidedAnalysis,
    settings: &adding::Settings,
    plan: &Plan,
    route: ReadsRoute,
) -> Result<PathBuf> {
    let reads = run_reads(analysis)?;
    let parent = run
        .parent()
        .context("No parent folder for this analysis.")?;
    let name = folder_name(parent, &plan.experiment);
    let card = own_card(&folder::card(run)?, None, plan);
    let all: HashSet<&str> = plan.pairs().map(|(_, own)| own).collect();
    let made = guided::create_prepared(
        GuidedKind::BulkRnaseq,
        GuidedLanguage::R,
        parent.to_str().context("The run's folder isn't UTF-8.")?,
        &name,
        |data| {
            let inputs = link_reads(data, run, plan, &all)?;
            write_sheet(
                data.parent().context("Missing analysis folder.")?,
                &plan.selection,
                &inputs,
            )?;
            Ok((
                inputs,
                card,
                Some(GuidedReads {
                    selection: plan.selection.clone(),
                    reference: reads.reference.clone(),
                    tools: reads.tools.clone(),
                    counts: None,
                    pipeline: (route == ReadsRoute::Pipeline)
                        .then(|| pipeline_record(analysis, plan))
                        .flatten(),
                    atac: None,
                    compare_in_report: false,
                    fastq_checksum_issues: Default::default(),
                    counted_in: Some(Box::new(plan.counted_in.clone())),
                    made: Vec::new(),
                }),
            ))
        },
    )?;
    let filled = (|| {
        let _record = guided::record_lock(&made)?;
        let mut fresh = guided::read(&made)?;
        let quality = fill_results(run, &made, &fresh, settings, plan, route)?;
        counts::set_input(&made, &mut fresh, counts::file(route))?;
        reads_steps(&mut fresh, plan, &quality, None, route)?;
        guided::save_record(&made, &fresh)
    })();
    if let Err(error) = filled {
        // Nothing half made stays beside the run.
        let _ = fs::remove_dir_all(&made);
        return Err(error);
    }
    Ok(made)
}

/// A made analysis takes its experiment's samples as they are now (after
/// Move to…), and the run's counts as they are now (counted again, or the
/// other way's after Use These Counts): the samples gone leave with their
/// links and results, new ones come in, its table is its experiment's
/// again, and the steps after Read quality go out of date when the table
/// changed.
fn refresh(
    run: &Path,
    run_analysis: &GuidedAnalysis,
    settings: &adding::Settings,
    plan: &Plan,
    project: &Path,
    change: GuideChangeRow,
    route: ReadsRoute,
) -> Result<()> {
    let _record = guided::record_lock(project)?;
    let mut mine = guided::read(project)?;
    let reads = mine
        .reads
        .as_ref()
        .context("This analysis doesn't start from FASTQ.")?;
    let before: HashMap<String, String> = reads
        .selection
        .samples
        .iter()
        .map(|row| {
            let run_name = reads
                .counted_in
                .as_ref()
                .and_then(|c| c.run_names.get(&row.name))
                .unwrap_or(&row.name)
                .clone();
            (row.name.clone(), run_name)
        })
        .collect();
    let now: HashMap<&str, &str> = plan
        .pairs()
        .map(|(run_name, own)| (own, run_name))
        .collect();
    let kept = |own: &str| {
        before
            .get(own)
            .is_some_and(|run_name| now.get(own) == Some(&run_name.as_str()))
    };
    // The samples that left, or whose run sample changed, go: their links,
    // inputs and copied results.
    for (own, _) in before.iter().filter(|(own, _)| !kept(own)) {
        for input in mine
            .inputs
            .iter()
            .filter(|i| i.role == GuidedInputRole::Fastq && i.sample.as_deref() == Some(own))
        {
            let _ = fs::remove_file(project.join(&input.file));
        }
        remove_sample(project, own)?;
    }
    mine.inputs.retain(|input| {
        input.role != GuidedInputRole::Fastq || input.sample.as_deref().is_some_and(&kept)
    });
    let new: HashSet<&str> = now.keys().copied().filter(|own| !kept(own)).collect();
    let linked = link_reads(&project.join("data"), run, plan, &new)?;
    mine.inputs.extend(linked);
    let reads = mine
        .reads
        .as_mut()
        .context("This analysis doesn't start from FASTQ.")?;
    reads.selection = plan.selection.clone();
    reads.counted_in = Some(Box::new(plan.counted_in.clone()));
    if route == ReadsRoute::Pipeline {
        reads.pipeline = pipeline_record(run_analysis, plan);
    }
    write_sheet(project, &plan.selection, &mine.inputs)?;
    let card = own_card(&folder::card(run)?, folder::card(project).ok(), plan);
    folder::save_card(project, &card)?;
    let quality = fill_results(run, project, &mine, settings, plan, route)?;
    counts::set_input(project, &mut mine, counts::file(route))?;
    reads_steps(&mut mine, plan, &quality, Some(change), route)?;
    guided::save_record(project, &mine)
}

/// Move to…: a counted sample into another experiment (`to` a new name
/// makes one), or into none.
pub(crate) fn move_sample(run: &Path, sample: &str, to: Option<String>) -> Result<()> {
    let _lease = run::try_project_lock(run)
        .map_err(|_| anyhow!("The run is counting. Move samples once it ends."))?;
    let (from, to) = {
        let _record = guided::record_lock(run)?;
        let mut analysis = guided::read(run)?;
        let reads = run_reads(&analysis)?;
        let selection = &reads.selection;
        let from = selection.experiment_of(sample).map(str::to_owned);
        let to = to.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty());
        if let Some(to) = &to {
            super::check_name(to)?;
        }
        let to = to.map(|t| {
            selection
                .experiments()
                .into_iter()
                .find(|e| e.eq_ignore_ascii_case(&t))
                .map_or(t, str::to_owned)
        });
        if from == to {
            return Ok(());
        }
        if let Some(from) = &from
            && selection.samples_of(from).len() == 1
            && reads
                .made
                .iter()
                .any(|m| m.experiment == *from && present(m))
        {
            bail!(
                "{sample} is the last sample of {from}, whose analysis is made. Delete that analysis first, or move another sample in."
            );
        }
        let reads = analysis
            .reads
            .as_mut()
            .context("This analysis doesn't start from FASTQ.")?;
        let row = reads
            .selection
            .samples
            .iter_mut()
            .find(|row| row.included && row.name == sample)
            .with_context(|| format!("{sample} isn’t a sample of this run."))?;
        row.experiment.clone_from(&to);
        super::normalise(&mut reads.selection, true)?;
        ensure!(
            reads.selection.has_experiments(),
            "A run of several experiments keeps at least two. To make it one experiment, give every sample the same one in Your reads before counting."
        );
        guided::save_record(run, &analysis)?;
        (from, to)
    };
    after_change(
        run,
        GuideChangeRow {
            label: sample.to_owned(),
            from: Some(from.clone().unwrap_or_else(|| NONE.into())),
            to: to.clone().unwrap_or_else(|| NONE.into()),
        },
        &[from, to].into_iter().flatten().collect::<Vec<_>>(),
    )
}

/// After Move to… or Rename…: the experiments added up again, the two
/// experiments' analyses brought up to date, the others' words of the run
/// (how many samples of how many other experiments) kept true.
fn after_change(run: &Path, change: GuideChangeRow, changed: &[String]) -> Result<()> {
    let analysis = guided::read(run)?;
    let Some(route) = counts::in_use(&analysis) else {
        return Ok(());
    };
    adding::add_up(run, route, None)?;
    let reads = run_reads(&analysis)?;
    let counted = counted_names(run, &analysis);
    let settings = adding::settings(run, route)?;
    for made in reads.made.iter().filter(|m| present(m)) {
        let project = Path::new(&made.project);
        if changed.contains(&made.experiment) {
            let plan = plan(run, &analysis, &counted, &made.experiment)?;
            refresh(
                run,
                &analysis,
                &settings,
                &plan,
                project,
                change.clone(),
                route,
            )?;
        } else if let Ok(plan) = plan(run, &analysis, &counted, &made.experiment) {
            let _record = guided::record_lock(project)?;
            let mut mine = guided::read(project)?;
            if let Some(reads) = mine.reads.as_mut()
                && let Some(counted_in) = reads.counted_in.as_mut()
            {
                counted_in.other_samples = plan.counted_in.other_samples;
                counted_in.other_experiments = plan.counted_in.other_experiments;
                guided::save_record(project, &mine)?;
            }
        }
    }
    let _record = guided::record_lock(run)?;
    let mut analysis = guided::read(run)?;
    experiments_step(&mut analysis, &counted);
    guided::save_record(run, &analysis)
}

/// After the run counted again (Continue Counting, a sample counted after
/// it failed, the full pipeline continued) or Use These Counts switched
/// its way, with each experiment added up again: each made analysis whose
/// experiment's counts changed takes them and its later steps go out of
/// date; the others are left as they are (section 5).
pub(crate) fn refresh_made(run: &Path) -> Result<()> {
    let analysis = guided::read(run)?;
    let Some(route) = counts::in_use(&analysis) else {
        return Ok(());
    };
    let reads = run_reads(&analysis)?;
    let made: Vec<&MadeExperiment> = reads.made.iter().filter(|m| present(m)).collect();
    if made.is_empty() {
        return Ok(());
    }
    let counted = counted_names(run, &analysis);
    let settings = adding::settings(run, route)?;
    let run_name = analysis.name.clone();
    for made in made {
        let project = Path::new(&made.project);
        let plan = plan(run, &analysis, &counted, &made.experiment)?;
        let before = guided::read(project)
            .ok()
            .and_then(|mine| counts::in_use(&mine));
        let theirs = adding::folder(run, &made.experiment).join("gene_counts.tsv");
        let unchanged = before == Some(route)
            && renamed_table(&theirs, &plan.own)
                .ok()
                .zip(fs::read_to_string(project.join(counts::file(route))).ok())
                .is_some_and(|(theirs, mine)| theirs == mine);
        if unchanged {
            continue;
        }
        let change = match before.filter(|way| *way != route) {
            Some(way) => GuideChangeRow {
                label: "Counts".into(),
                from: Some(way_words(way).into()),
                to: format!("{}, as {run_name} uses now", way_words(route)),
            },
            None => GuideChangeRow {
                label: "Counts".into(),
                from: None,
                to: format!("added up again after {run_name} counted again"),
            },
        };
        refresh(run, &analysis, &settings, &plan, project, change, route)?;
    }
    let _record = guided::record_lock(run)?;
    let mut analysis = guided::read(run)?;
    experiments_step(&mut analysis, &counted);
    guided::save_record(run, &analysis)
}

/// A way of counting, in History's words.
fn way_words(route: ReadsRoute) -> &'static str {
    match route {
        ReadsRoute::Pipeline => "the full pipeline’s counts",
        ReadsRoute::Quick | ReadsRoute::SingleCell => "the quick count’s counts",
    }
}

/// Rename…: an experiment's name in the run, its folder of tables and its
/// analysis's record (the analysis's folder keeps its name).
pub(crate) fn rename(run: &Path, from: &str, to: &str) -> Result<()> {
    let _lease = run::try_project_lock(run)
        .map_err(|_| anyhow!("The run is counting. Rename experiments once it ends."))?;
    let to = to.trim();
    super::check_name(to)?;
    let made = {
        let _record = guided::record_lock(run)?;
        let mut analysis = guided::read(run)?;
        let reads = run_reads(&analysis)?;
        let from = reads
            .selection
            .experiments()
            .into_iter()
            .find(|e| *e == from)
            .with_context(|| format!("{from} isn’t an experiment of this run."))?
            .to_owned();
        if from == to {
            return Ok(());
        }
        ensure!(
            !reads
                .selection
                .experiments()
                .into_iter()
                .any(|e| e != from && e.eq_ignore_ascii_case(to)),
            "{to} is an experiment already. Move the samples into it instead."
        );
        let reads = analysis
            .reads
            .as_mut()
            .context("This analysis doesn't start from FASTQ.")?;
        for row in &mut reads.selection.samples {
            if row.experiment.as_deref() == Some(&from) {
                row.experiment = Some(to.to_owned());
            }
        }
        let mut made = None;
        for entry in &mut reads.made {
            if entry.experiment == from {
                entry.experiment = to.to_owned();
                made = Some(entry.project.clone());
            }
        }
        guided::save_record(run, &analysis)?;
        // The tables move with the name; the script names its folder, so
        // it is written again for the same list (no adding up needed).
        let old = adding::folder(run, &from);
        let new = adding::folder(run, to);
        if old.is_dir() && new.symlink_metadata().is_err() {
            fs::rename(&old, &new)?;
        }
        if let Some(route) = counts::in_use(&analysis)
            && let Ok(settings) = adding::settings(run, route)
        {
            let counted = adding::counted(run, route)?;
            let samples = analysis
                .reads
                .as_ref()
                .map(|r| r.selection.samples_of(to))
                .unwrap_or_default();
            if let Some(planned) = adding::planned(&settings, &counted, &samples, to)
                && new.join(adding::LIST).is_file()
            {
                crate::files::write_atomic(&new.join(adding::SCRIPT), planned.script.as_bytes())?;
            }
        }
        made
    };
    if let Some(project) = made {
        let project = Path::new(&project);
        if guided::read(project).is_ok() {
            let _record = guided::record_lock(project)?;
            let mut mine = guided::read(project)?;
            if let Some(counted_in) = mine
                .reads
                .as_mut()
                .and_then(|reads| reads.counted_in.as_mut())
            {
                counted_in.experiment = to.to_owned();
                guided::save_record(project, &mine)?;
            }
        }
    }
    Ok(())
}
