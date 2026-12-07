//! Both counts, side by side (FASTQ phase 4b; `docs/design/fastq-nfcore-plan.md`,
//! section 8, drawn in screen 7). Per sample and per gene from the two
//! tables and the two Read qualities; one figure of each gene's mean count
//! both ways; the genes that differ most, with the reason where the
//! annotation tells it; and Find changed genes' own request run on both
//! tables, with the same groups and settings, in a job. Tables and figure
//! go to `results/compare/`. It names no winner: there is no true count to
//! measure against, so how closely the two agree is the finding.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail, ensure};
use sandhill_proto::{
    COMPARE_FOLDER, GuidedAnalysis, GuidedFigure, GuidedStepId, PIPELINE_COUNTS, QuickDeSettings,
    QuickRequest, READS_COUNTS, ReadsCompareChanged, ReadsCompareChangedState,
    ReadsCompareComparison, ReadsCompareGene, ReadsCompareGenes, ReadsCompareSample,
    ReadsCompareWay, ReadsComparison, ReadsDifferReason, ReadsQuality, ReadsRoute,
};
use serde::{Deserialize, Serialize};

use super::{counts, pipeline, run};
use crate::quick::{guided, run as quick_run};

/// The changed genes' job, which also finds it among the jobs.
pub(crate) const TITLE: &str = "Comparing the changed genes";
const CONTROL: &str = ".sandhill/compare";
const CACHE: &str = ".sandhill/compare/counts.json";
const CHANGED: &str = ".sandhill/compare/changed.json";
const FAILED: &str = ".sandhill/compare/changed-failed.json";
const SCRIPT: &str = ".sandhill/compare/changed.R";
const PLOT: &str = include_str!("../../../assets/quick/compare-counts.R");
/// Genes that differ most are picked among genes with at least this mean
/// count either way, so a gene with 0 against 40 counts isn't one.
const FLOOR: f64 = 100.;
/// How many genes that differ most are kept; the page shows the first.
const DIFFER: usize = 20;
/// Bumped when the numbers are worked out differently, so old caches go.
const VERSION: u32 = 2;

const GENES: &str = "results/compare/genes.tsv";
const SAMPLES: &str = "results/compare/samples.tsv";
const DIFFERS: &str = "results/compare/genes-that-differ-most.tsv";
const FIGURE: &str = "results/compare/counts-both-ways.png";
const CHANGED_TABLE: &str = "results/compare/changed-genes.tsv";
pub(crate) const FIGURE_LABEL: &str = "Each gene’s mean count, both ways";

/// A count table: its samples and, per gene, its symbol and counts.
pub(crate) struct Table {
    pub samples: Vec<String>,
    pub genes: Vec<(String, String, Vec<f64>)>,
}

pub(crate) fn read_table(path: &Path) -> Result<Table> {
    let text = fs::read_to_string(path)
        .with_context(|| format!("The count table {} can't be read.", path.display()))?;
    let mut lines = text.lines();
    let header: Vec<&str> = lines
        .next()
        .context("A count table is empty.")?
        .split('\t')
        .collect();
    ensure!(
        header.len() > 2 && header[0] == "gene_id" && header[1] == "gene_name",
        "A count table doesn't start with gene_id and gene_name."
    );
    let samples: Vec<String> = header[2..].iter().map(|s| (*s).to_owned()).collect();
    let mut genes = Vec::new();
    for line in lines.filter(|line| !line.is_empty()) {
        let fields: Vec<&str> = line.split('\t').collect();
        ensure!(
            fields.len() == header.len(),
            "A count table has a row of the wrong length."
        );
        let values = fields[2..]
            .iter()
            .map(|value| value.parse::<f64>().unwrap_or(0.))
            .collect();
        genes.push((fields[0].to_owned(), fields[1].to_owned(), values));
    }
    Ok(Table { samples, genes })
}

/// Pearson's correlation, when both sides vary.
pub(crate) fn pearson(pairs: &[(f64, f64)]) -> Option<f64> {
    let n = pairs.len() as f64;
    if pairs.len() < 3 {
        return None;
    }
    let (mx, my) = pairs
        .iter()
        .fold((0., 0.), |(a, b), (x, y)| (a + x / n, b + y / n));
    let (mut sxy, mut sxx, mut syy) = (0., 0., 0.);
    for (x, y) in pairs {
        sxy += (x - mx) * (y - my);
        sxx += (x - mx) * (x - mx);
        syy += (y - my) * (y - my);
    }
    (sxx > 0. && syy > 0.)
        .then(|| sxy / (sxx * syy).sqrt())
        .filter(|r| r.is_finite())
}

/// Each gene's sequence and symbol, from the annotation's transcript or
/// gene lines.
fn places(annotation: &Path) -> Result<HashMap<String, (String, String)>> {
    let file = fs::File::open(annotation)?;
    let raw: Box<dyn Read> = if annotation.extension().is_some_and(|ext| ext == "gz") {
        Box::new(flate2::read::MultiGzDecoder::new(file))
    } else {
        Box::new(file)
    };
    let attr = |attributes: &str, name: &str| -> Option<String> {
        attributes.split(';').find_map(|attr| {
            let (key, value) = attr.trim().split_once(' ')?;
            (key == name).then(|| value.trim().trim_matches('"').to_owned())
        })
    };
    let mut places = HashMap::new();
    let mut input = BufReader::new(raw);
    let mut line = String::new();
    while input.read_line(&mut line)? != 0 {
        let mut fields = line.trim_end().splitn(9, '\t');
        let sequence = fields.next().unwrap_or_default();
        let kind = fields.nth(1);
        if matches!(kind, Some("gene" | "transcript"))
            && let Some(attributes) = fields.nth(5)
            && let Some(id) = attr(attributes, "gene_id")
            && !places.contains_key(&id)
        {
            let name = attr(attributes, "gene_name").unwrap_or_else(|| id.clone());
            places.insert(id, (sequence.to_owned(), name));
        }
        line.clear();
    }
    ensure!(!places.is_empty(), "The annotation names no genes.");
    Ok(places)
}

/// What the tables alone say, kept until either table changes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Numbers {
    version: u32,
    key: String,
    correlations: BTreeMap<String, f64>,
    genes: ReadsCompareGenes,
    differ: Vec<ReadsCompareGene>,
    quick_samples: Vec<String>,
    pipeline_samples: Vec<String>,
    quick_genes: usize,
    pipeline_genes: usize,
    figure: Option<GuidedFigure>,
    figure_note: Option<String>,
    files: Vec<String>,
}

fn key(project: &Path) -> Result<String> {
    Ok(format!(
        "{}:{}",
        guided::file_sha256(&project.join(READS_COUNTS))?,
        guided::file_sha256(&project.join(PIPELINE_COUNTS))?
    ))
}

/// A chromosome's plain name: `chr6` is 6.
fn chromosome(sequence: &str) -> String {
    sequence.strip_prefix("chr").unwrap_or(sequence).to_owned()
}

fn ranked_score(quick_mean: f64, pipeline_mean: f64) -> Option<f64> {
    // An undefined mean cannot be ranked. Keep the gene in the table,
    // and keep the rest of the comparison usable.
    (quick_mean.is_finite() && pipeline_mean.is_finite() && quick_mean.max(pipeline_mean) >= FLOOR)
        .then(|| ((pipeline_mean + 1.) / (quick_mean + 1.)).log2().abs())
        .filter(|score| score.is_finite())
}

/// The numbers from the two tables, the annotation and R's figure.
fn work_out(
    project: &Path,
    key: String,
    annotation: Option<&Path>,
    rscript: Option<&Path>,
) -> Result<Numbers> {
    let quick = read_table(&project.join(READS_COUNTS))?;
    let full = read_table(&project.join(PIPELINE_COUNTS))?;
    let by_id: HashMap<&str, usize> = full
        .genes
        .iter()
        .enumerate()
        .map(|(at, (id, _, _))| (id.as_str(), at))
        .collect();
    // Both tables carry the annotation's versioned ids; if a table lost the
    // versions, they are matched without them.
    let strip = |id: &str| id.split_once('.').map_or(id, |(stem, _)| stem).to_owned();
    let direct = quick
        .genes
        .iter()
        .filter(|(id, _, _)| by_id.contains_key(id.as_str()))
        .count();
    let stripped: Option<HashMap<String, usize>> =
        (direct * 2 < quick.genes.len().min(full.genes.len())).then(|| {
            full.genes
                .iter()
                .enumerate()
                .map(|(at, (id, _, _))| (strip(id), at))
                .collect()
        });
    let partner = |id: &str| -> Option<usize> {
        match &stripped {
            Some(map) => map.get(&strip(id)).copied(),
            None => by_id.get(id).copied(),
        }
    };
    let common: Vec<String> = quick
        .samples
        .iter()
        .filter(|s| full.samples.contains(s))
        .cloned()
        .collect();
    let qi: Vec<usize> = common
        .iter()
        .map(|s| quick.samples.iter().position(|q| q == s).unwrap_or(0))
        .collect();
    let pi: Vec<usize> = common
        .iter()
        .map(|s| full.samples.iter().position(|p| p == s).unwrap_or(0))
        .collect();
    // Genes in both, with their two counts per common sample.
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    let mut matched = HashSet::new();
    for (at, (id, _, _)) in quick.genes.iter().enumerate() {
        if let Some(other) = partner(id) {
            pairs.push((at, other));
            matched.insert(other);
        }
    }
    let only_quick: Vec<usize> = (0..quick.genes.len())
        .filter(|at| partner(&quick.genes[*at].0).is_none())
        .collect();
    let only_pipeline = full.genes.len() - matched.len();
    let mut correlations = BTreeMap::new();
    for (c, sample) in common.iter().enumerate() {
        let points: Vec<(f64, f64)> = pairs
            .iter()
            .map(|(q, p)| (quick.genes[*q].2[qi[c]], full.genes[*p].2[pi[c]]))
            .filter(|(q, p)| *q > 0. || *p > 0.)
            .map(|(q, p)| ((q + 1.).log2(), (p + 1.).log2()))
            .collect();
        if let Some(r) = pearson(&points) {
            correlations.insert(sample.clone(), r);
        }
    }
    let mean = |values: &[f64], at: &[usize]| {
        if at.is_empty() {
            0.
        } else {
            at.iter().map(|i| values[*i]).sum::<f64>() / at.len() as f64
        }
    };
    // Where each gene sits: the full pipeline's genome holds the sequences
    // of the genes in its table; a gene only the quick count has, on a
    // sequence none of those are on, is on a patch or alternative version.
    let placed = annotation.and_then(|path| match places(path) {
        Ok(places) => Some(places),
        Err(error) => {
            eprintln!("The annotation couldn't be read for the comparison: {error:#}");
            None
        }
    });
    let place = |id: &str| -> Option<&(String, String)> { placed.as_ref()?.get(id) };
    let genome: BTreeSet<&str> = full
        .genes
        .iter()
        .filter_map(|(id, _, _)| place(id).map(|(sequence, _)| sequence.as_str()))
        .collect();
    let off_genome =
        |id: &str| place(id).is_some_and(|(sequence, _)| !genome.contains(sequence.as_str()));
    let only_quick_off_genome = placed.as_ref().map(|_| {
        only_quick
            .iter()
            .filter(|at| off_genome(&quick.genes[**at].0))
            .count()
    });
    // Symbols with copies only the quick count has.
    let copies: HashSet<&str> = only_quick
        .iter()
        .filter(|at| off_genome(&quick.genes[**at].0))
        .map(|at| quick.genes[*at].1.as_str())
        .collect();
    let mut scored: Vec<(f64, ReadsCompareGene)> = pairs
        .iter()
        .filter_map(|(q, p)| {
            let (id, name, values) = &quick.genes[*q];
            let quick_mean = mean(values, &qi);
            let pipeline_mean = mean(&full.genes[*p].2, &pi);
            let score = ranked_score(quick_mean, pipeline_mean)?;
            let reason = (copies.contains(name.as_str())).then(|| {
                place(id).map(|(sequence, _)| ReadsDifferReason::Copies {
                    chromosome: chromosome(sequence),
                })
            });
            Some((
                score,
                ReadsCompareGene {
                    gene_id: id.clone(),
                    gene_name: name.clone(),
                    quick_mean,
                    pipeline_mean,
                    reason: reason.flatten(),
                },
            ))
        })
        .collect();
    scored.sort_by(|a, b| b.0.total_cmp(&a.0));
    let differ: Vec<ReadsCompareGene> = scored
        .into_iter()
        .take(DIFFER)
        .map(|(_, gene)| gene)
        .collect();
    let low = correlations.values().copied().reduce(f64::min);
    let high = correlations.values().copied().reduce(f64::max);

    // The files: the genes both ways, the samples, the genes that differ
    // most, and the figure.
    run_plain_dir(&project.join(COMPARE_FOLDER))?;
    let shown: HashSet<&str> = differ.iter().take(4).map(|g| g.gene_id.as_str()).collect();
    let mut table = String::from(
        "gene_id\tgene_name\tmean_quick\tmean_pipeline\tin_quick\tin_pipeline\tsequence\tdiffers_most\n",
    );
    for (q, p) in &pairs {
        let (id, name, values) = &quick.genes[*q];
        let _ = writeln!(
            table,
            "{id}\t{name}\t{:.3}\t{:.3}\ttrue\ttrue\t{}\t{}",
            mean(values, &qi),
            mean(&full.genes[*p].2, &pi),
            place(id).map_or("", |(s, _)| s.as_str()),
            shown.contains(id.as_str())
        );
    }
    for at in &only_quick {
        let (id, name, values) = &quick.genes[*at];
        let _ = writeln!(
            table,
            "{id}\t{name}\t{:.3}\t\ttrue\tfalse\t{}\tfalse",
            mean(values, &qi),
            place(id).map_or("", |(s, _)| s.as_str()),
        );
    }
    for (at, (id, name, values)) in full.genes.iter().enumerate() {
        if !matched.contains(&at) {
            let _ = writeln!(
                table,
                "{id}\t{name}\t\t{:.3}\tfalse\ttrue\t{}\tfalse",
                mean(values, &pi),
                place(id).map_or("", |(s, _)| s.as_str()),
            );
        }
    }
    crate::files::write_atomic(&project.join(GENES), table.as_bytes())?;
    let mut differs = String::from("gene_id\tgene_name\tmean_quick\tmean_pipeline\treason\n");
    for gene in &differ {
        let reason = match &gene.reason {
            Some(ReadsDifferReason::Copies { chromosome }) => format!(
                "In the quick count it shares its reads with its copies on alternative versions of chromosome {chromosome}."
            ),
            None => "Not known.".into(),
        };
        let _ = writeln!(
            differs,
            "{}\t{}\t{:.1}\t{:.1}\t{reason}",
            gene.gene_id, gene.gene_name, gene.quick_mean, gene.pipeline_mean
        );
    }
    crate::files::write_atomic(&project.join(DIFFERS), differs.as_bytes())?;
    let (figure, figure_note) = match rscript {
        Some(rscript) => match draw(project, rscript) {
            Ok(figure) => (Some(figure), None),
            Err(error) => (None, Some(format!("{FIGURE_LABEL} skipped. {error:#}"))),
        },
        None => (
            None,
            Some(format!(
                "{FIGURE_LABEL} skipped. Drawing it needs R: the analysis's, Sandhill's counting R, or one on this server."
            )),
        ),
    };
    let mut files = vec![GENES.to_owned(), DIFFERS.to_owned()];
    files.extend(figure.as_ref().map(|f| f.file.clone()));
    Ok(Numbers {
        version: VERSION,
        key,
        correlations,
        genes: ReadsCompareGenes {
            quick: quick.genes.len(),
            pipeline: full.genes.len(),
            both: pairs.len(),
            only_quick: only_quick.len(),
            only_quick_off_genome,
            only_pipeline,
            correlation_low: low,
            correlation_high: high,
            floor: FLOOR,
        },
        differ,
        quick_samples: quick.samples,
        pipeline_samples: full.samples,
        quick_genes: quick.genes.len(),
        pipeline_genes: full.genes.len(),
        figure,
        figure_note,
        files,
    })
}

fn run_plain_dir(path: &Path) -> Result<()> {
    fs::create_dir_all(path)?;
    ensure!(
        fs::symlink_metadata(path)?.is_dir(),
        "{} isn't a folder.",
        path.display()
    );
    Ok(())
}

/// The figure, by base R without the person's R libraries.
fn draw(project: &Path, rscript: &Path) -> Result<GuidedFigure> {
    let target = project.join(FIGURE);
    let status = Command::new(rscript)
        .args(["--vanilla", "-e", PLOT, GENES, FIGURE])
        .env_remove("R_HOME")
        .env_remove("R_LIBS")
        .env_remove("R_LIBS_USER")
        .env_remove("R_LIBS_SITE")
        .current_dir(project)
        .status()?;
    ensure!(
        status.success() && target.is_file(),
        "R stopped while drawing it."
    );
    Ok(GuidedFigure {
        file: FIGURE.into(),
        label: FIGURE_LABEL.into(),
        plot: None,
        table: None,
    })
}

/// The cached numbers, or worked out again when a table changed.
fn numbers(project: &Path) -> Result<Numbers> {
    let key = key(project)?;
    if let Some(cached) = fs::read(project.join(CACHE))
        .ok()
        .and_then(|text| serde_json::from_slice::<Numbers>(&text).ok())
        .filter(|cached| cached.key == key && cached.version == VERSION)
    {
        return Ok(cached);
    }
    let annotation = run::annotation(project).or_else(|| {
        let work = pipeline::work(project).ok()?;
        let name = &work.plan.reference.files.get(1)?.name;
        Some(
            Path::new(&work.plan.reference.folder)
                .join("sources")
                .join(name),
        )
    });
    let rscript = pipeline::run::rscript(project, &pipeline::run::Rscript::Find);
    let numbers = work_out(
        project,
        key,
        annotation.as_deref().filter(|path| path.is_file()),
        rscript.as_deref(),
    )?;
    run_plain_dir(&project.join(CONTROL))?;
    crate::files::write_atomic(&project.join(CACHE), &serde_json::to_vec(&numbers)?)?;
    Ok(numbers)
}

/// The tick for the report's paragraph.
pub(crate) fn set_in_report(project: &Path, on: bool) -> Result<GuidedAnalysis> {
    let _record = guided::record_lock(project)?;
    let mut analysis = guided::read(project)?;
    analysis
        .reads
        .as_mut()
        .context("This analysis doesn't start from FASTQ.")?
        .compare_in_report = on;
    guided::save_record(project, &analysis)?;
    Ok(analysis)
}

/// Find changed genes' own request, as it last ran: the table it read and
/// its settings.
pub(crate) fn changed_request(analysis: &GuidedAnalysis) -> Option<QuickDeSettings> {
    analysis
        .steps
        .iter()
        .find(|step| step.id == GuidedStepId::Changed)?
        .requests
        .iter()
        .rev()
        .find_map(|request| match request {
            QuickRequest::Differential { settings, .. } => Some((**settings).clone()),
            _ => None,
        })
}

/// What the changed genes were compared on: both tables and the settings.
fn changed_key(project: &Path, settings: &QuickDeSettings) -> Result<String> {
    let settings = serde_json::to_vec(settings)?;
    Ok(format!(
        "{}:{}",
        key(project)?,
        sandhill_proto::hex(&<sha2::Sha256 as sha2::Digest>::digest(&settings))
    ))
}

#[derive(Serialize, Deserialize)]
struct ChangedSaved {
    key: String,
    changed: ReadsCompareChanged,
}

#[derive(Serialize, Deserialize)]
struct FailedSaved {
    key: String,
    message: String,
}

fn changed_state(
    project: &Path,
    analysis: &GuidedAnalysis,
    running: Option<Option<u64>>,
) -> Result<(ReadsCompareChangedState, Option<ReadsCompareChanged>)> {
    let saved = fs::read(project.join(CHANGED))
        .ok()
        .and_then(|text| serde_json::from_slice::<ChangedSaved>(&text).ok());
    if let Some(started_at) = running {
        return Ok((
            ReadsCompareChangedState::Running { started_at },
            saved.map(|saved| saved.changed),
        ));
    }
    let Some(settings) = changed_request(analysis) else {
        return Ok((ReadsCompareChangedState::WaitingForSettings, None));
    };
    let key = changed_key(project, &settings)?;
    if let Some(saved) = saved.filter(|saved| saved.key == key) {
        return Ok((ReadsCompareChangedState::Done, Some(saved.changed)));
    }
    if let Some(failed) = fs::read(project.join(FAILED))
        .ok()
        .and_then(|text| serde_json::from_slice::<FailedSaved>(&text).ok())
        .filter(|failed| failed.key == key)
    {
        return Ok((
            ReadsCompareChangedState::Failed {
                message: failed.message,
            },
            None,
        ));
    }
    Ok((ReadsCompareChangedState::Ready, None))
}

fn tool(analysis: &GuidedAnalysis, name: &str) -> Option<String> {
    analysis
        .reads
        .as_ref()?
        .tools
        .iter()
        .find(|tool| tool.name.eq_ignore_ascii_case(name))
        .map(|tool| tool.version.clone())
}

/// Both counts side by side, once both ways have counted. `running` is the
/// changed genes' job, when one runs, with when it started.
pub(crate) fn comparison(
    project: &Path,
    running: Option<Option<u64>>,
) -> Result<Option<ReadsComparison>> {
    if run::handed(project)?.is_none() || pipeline::handed(project)?.is_none() {
        return Ok(None);
    }
    let analysis = guided::read(project)?;
    let numbers = numbers(project)?;
    let in_use = counts::in_use(&analysis);
    let quick_quality = run::read_quality(project).ok().flatten();
    let pipeline_quality = pipeline::quality::saved(project);
    let samples = samples(&numbers, quick_quality.as_ref(), pipeline_quality.as_ref());
    let (changed_state, changed) = changed_state(project, &analysis, running)?;
    let reads = analysis.reads.as_ref();
    let record = reads.and_then(|reads| reads.pipeline.as_ref());
    let quick_elapsed = run::state(project, None)
        .ok()
        .map(|state| state.elapsed_seconds)
        .filter(|seconds| *seconds > 0);
    let pipeline_elapsed = pipeline::run_state(project, None, false)
        .ok()
        .map(|state| state.elapsed_seconds)
        .filter(|seconds| *seconds > 0);
    write_samples(project, &samples)?;
    let mut files = numbers.files.clone();
    files.push(SAMPLES.into());
    if changed.is_some() && project.join(CHANGED_TABLE).is_file() {
        files.push(CHANGED_TABLE.into());
    }
    Ok(Some(ReadsComparison {
        quick: ReadsCompareWay {
            route: ReadsRoute::Quick,
            elapsed_seconds: quick_elapsed,
            genes: numbers.quick_genes,
            samples: numbers.quick_samples.clone(),
            in_use: in_use == Some(ReadsRoute::Quick),
        },
        pipeline: ReadsCompareWay {
            route: ReadsRoute::Pipeline,
            elapsed_seconds: pipeline_elapsed,
            genes: numbers.pipeline_genes,
            samples: numbers.pipeline_samples.clone(),
            in_use: in_use == Some(ReadsRoute::Pipeline),
        },
        samples,
        genes: numbers.genes.clone(),
        figure: numbers.figure.clone(),
        figure_note: numbers.figure_note.clone(),
        differ: numbers.differ.clone(),
        only_pipeline_samples: numbers
            .pipeline_samples
            .iter()
            .filter(|s| !numbers.quick_samples.contains(s))
            .cloned()
            .collect(),
        only_quick_samples: numbers
            .quick_samples
            .iter()
            .filter(|s| !numbers.pipeline_samples.contains(s))
            .cloned()
            .collect(),
        quick_index: reads
            .and_then(|reads| reads.reference.as_ref())
            .map(|reference| reference.index),
        quick_fastp: tool(&analysis, "fastp"),
        quick_salmon: tool(&analysis, "salmon").or_else(|| {
            reads
                .and_then(|reads| reads.reference.as_ref())
                .map(|reference| reference.salmon_version.clone())
        }),
        pipeline_release: record.map_or_else(
            || pipeline::PIN.label(),
            |record| format!("{} {}", record.name, record.release),
        ),
        pipeline_salmon: Some(pipeline::PIN.salmon_version.clone()),
        reference: record
            .map(|record| &record.reference)
            .or_else(|| reads.and_then(|reads| reads.reference.as_ref()))
            .map(|reference| format!("{} {}", reference.origin.provider(), reference.release)),
        changed_state,
        changed,
        files,
        in_report: reads.is_some_and(|reads| reads.compare_in_report),
    }))
}

/// Each sample both ways, from the two Read qualities and correlations.
fn samples(
    numbers: &Numbers,
    quick: Option<&ReadsQuality>,
    full: Option<&ReadsQuality>,
) -> Vec<ReadsCompareSample> {
    let mut names: Vec<String> = numbers.quick_samples.clone();
    for name in &numbers.pipeline_samples {
        if !names.contains(name) {
            names.push(name.clone());
        }
    }
    names
        .into_iter()
        .map(|name| {
            let q = quick.and_then(|q| q.samples.iter().find(|s| s.sample == name));
            let p = full.and_then(|p| p.samples.iter().find(|s| s.sample == name));
            ReadsCompareSample {
                paired: q.or(p).is_some_and(|s| s.paired),
                reads: q.and_then(|s| s.reads).or_else(|| p.and_then(|s| s.reads)),
                kept_quick: q.and_then(|s| s.percent_kept),
                kept_pipeline: p.and_then(|s| s.percent_kept),
                counted_quick: q.and_then(|s| s.percent_counted),
                aligned_pipeline: p.and_then(|s| s.percent_aligned),
                library_quick: q.and_then(|s| s.library_type.clone()),
                library_pipeline: p.and_then(|s| s.library_type.clone()),
                correlation: numbers.correlations.get(&name).copied(),
                sample: name,
            }
        })
        .collect()
}

fn write_samples(project: &Path, samples: &[ReadsCompareSample]) -> Result<()> {
    let cell = |v: Option<f64>| v.map(|v| format!("{v:.2}")).unwrap_or_default();
    let mut text = String::from(
        "sample\treads\tkept_quick\tkept_pipeline\tcounted_quick\taligned_pipeline\tlibrary_quick\tlibrary_pipeline\tcorrelation\n",
    );
    for s in samples {
        let _ = writeln!(
            text,
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            s.sample,
            s.reads.map(|r| r.to_string()).unwrap_or_default(),
            cell(s.kept_quick),
            cell(s.kept_pipeline),
            cell(s.counted_quick),
            cell(s.aligned_pipeline),
            s.library_quick.as_deref().unwrap_or(""),
            s.library_pipeline.as_deref().unwrap_or(""),
            s.correlation.map(|r| format!("{r:.4}")).unwrap_or_default(),
        );
    }
    run_plain_dir(&project.join(COMPARE_FOLDER))?;
    crate::files::write_atomic(&project.join(SAMPLES), text.as_bytes())
}

// ---- The changed genes, both ways ------------------------------------------

/// The job that runs Find changed genes on both tables.
pub(crate) fn launch(
    executable: &Path,
    project: &Path,
    record: &Path,
) -> Result<crate::terminal::Launch> {
    let analysis = guided::read(project)?;
    ensure!(
        changed_request(&analysis).is_some(),
        "Find changed genes runs first: the comparison uses its groups and settings."
    );
    ensure!(
        run::handed(project)?.is_some() && pipeline::handed(project)?.is_some(),
        "Both counts are needed to compare the changed genes."
    );
    Ok(crate::terminal::Launch {
        kind: sandhill_proto::TERMINAL_JOB.into(),
        title: TITLE.into(),
        program: executable.to_path_buf(),
        args: vec![
            "reads-compare".into(),
            "--project".into(),
            project.to_string_lossy().into_owned(),
            "--record".into(),
            record.to_string_lossy().into_owned(),
        ],
        env: Vec::new(),
        cwd: project.to_path_buf(),
        project: Some(project.to_string_lossy().into_owned()),
        options: Default::default(),
        size: None,
        job: None,
    })
}

fn route_folder(route: ReadsRoute) -> String {
    format!(
        "{COMPARE_FOLDER}/changed/{}",
        match route {
            ReadsRoute::Quick | ReadsRoute::SingleCell => "quick",
            ReadsRoute::Pipeline => "pipeline",
        }
    )
}

/// The R the changed genes run with: the analysis's, as Find changed
/// genes', else one on this server.
fn analysis_rscript(project: &Path) -> Option<PathBuf> {
    crate::jobs::project_rscript(project).or_else(|| crate::agents::find("Rscript"))
}

/// Run by the job: Find changed genes' recorded request on each table,
/// with the same groups and settings, then what each found.
#[doc(hidden)]
pub fn changed_job(project: &Path, _record: &Path) -> Result<()> {
    let analysis = guided::read(project)?;
    let settings = changed_request(&analysis)
        .context("Find changed genes runs first: the comparison uses its groups and settings.")?;
    let key = changed_key(project, &settings)?;
    let result = run_changed(project, &settings, analysis_rscript(project).as_deref());
    run_plain_dir(&project.join(CONTROL))?;
    match result {
        Ok(changed) => {
            let _ = fs::remove_file(project.join(FAILED));
            crate::files::write_atomic(
                &project.join(CHANGED),
                &serde_json::to_vec(&ChangedSaved { key, changed })?,
            )?;
            println!("The changed genes are compared.");
            Ok(())
        }
        Err(error) => {
            let message = format!("{error:#}");
            println!("{message}");
            crate::files::write_atomic(
                &project.join(FAILED),
                &serde_json::to_vec(&FailedSaved {
                    key,
                    message: message.clone(),
                })?,
            )?;
            Err(error)
        }
    }
}

/// The two runs and the comparison of their results.
pub(crate) fn run_changed(
    project: &Path,
    settings: &QuickDeSettings,
    rscript: Option<&Path>,
) -> Result<ReadsCompareChanged> {
    let rscript = rscript.context("Comparing the changed genes needs the analysis's R.")?;
    let quick = read_table(&project.join(READS_COUNTS))?;
    let full = read_table(&project.join(PIPELINE_COUNTS))?;
    let samples: Vec<String> = settings
        .samples
        .iter()
        .filter(|s| quick.samples.contains(s) && full.samples.contains(s))
        .cloned()
        .collect();
    ensure!(
        samples.len() >= 2,
        "Fewer than two of Find changed genes' samples are in both tables."
    );
    let mut code = quick_run::define_code();
    code.push('\n');
    let mut tokens = Vec::new();
    for route in [ReadsRoute::Quick, ReadsRoute::Pipeline] {
        let folder = project.join(route_folder(route));
        if folder.exists() {
            fs::remove_dir_all(&folder)?;
        }
        fs::create_dir_all(&folder)?;
        let table = "sandhill_compare_counts".to_owned();
        let load = QuickRequest::Load {
            file: project
                .join(counts::file(route))
                .to_string_lossy()
                .into_owned(),
            sheet: None,
            name: table.clone(),
        };
        let mut de = settings.clone();
        de.samples.clone_from(&samples);
        de.directory = folder.to_string_lossy().into_owned();
        let differential = QuickRequest::Differential {
            table,
            settings: Box::new(de),
        };
        for request in [load, differential] {
            let token = uuid::Uuid::new_v4().simple().to_string();
            code.push_str(&quick_run::visible_code(&request, &token, project, None)?);
            code.push('\n');
            tokens.push(token);
        }
    }
    run_plain_dir(&project.join(CONTROL))?;
    crate::files::write_atomic(&project.join(SCRIPT), code.as_bytes())?;
    println!(
        "Finding changed genes on both tables, with the same groups and settings ({} samples).",
        samples.len()
    );
    let output = Command::new(rscript)
        .arg(SCRIPT)
        .current_dir(project)
        .output()
        .context("The analysis's R couldn't start.")?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    print!("{stdout}");
    eprint!("{}", String::from_utf8_lossy(&output.stderr));
    for token in &tokens {
        let reply = quick_run::reply(&stdout, token).with_context(|| {
            let stderr = String::from_utf8_lossy(&output.stderr);
            stderr
                .lines()
                .rev()
                .find(|line| !line.trim().is_empty())
                .unwrap_or("R stopped.")
                .trim()
                .to_owned()
        })?;
        if let Some(message) = reply
            .get("problem")
            .and_then(|problem| problem.get("message"))
            .and_then(|message| message.as_str())
        {
            bail!("{message}");
        }
    }
    let changed = compare_changed(project, settings, samples)?;
    Ok(changed)
}

/// One CSV line's fields, as R's `write.csv` writes them.
fn csv_fields(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                field.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            ',' if !quoted => fields.push(std::mem::take(&mut field)),
            c => field.push(c),
        }
    }
    fields.push(field);
    fields
}

/// A gene's log2 fold change and adjusted p, as a results table has them.
type Row = (Option<f64>, Option<f64>);

/// A results table's genes with their log2 fold change and adjusted p.
fn read_results(path: &Path, gene: &str) -> Result<HashMap<String, Row>> {
    let text =
        fs::read_to_string(path).with_context(|| format!("{} can't be read.", path.display()))?;
    let mut lines = text.lines();
    let header = csv_fields(lines.next().context("A results table is empty.")?);
    let at = |name: &str| header.iter().position(|column| column == name);
    let id = at(gene).unwrap_or(0);
    let fc = at("log2FoldChange").context("A results table has no log2FoldChange.")?;
    let padj = at("padj").context("A results table has no padj.")?;
    let mut rows = HashMap::new();
    for line in lines.filter(|line| !line.is_empty()) {
        let fields = csv_fields(line);
        let number = |at: usize| fields.get(at).and_then(|v| v.parse::<f64>().ok());
        if let Some(name) = fields.get(id) {
            rows.insert(name.clone(), (number(fc), number(padj)));
        }
    }
    Ok(rows)
}

fn compare_changed(
    project: &Path,
    settings: &QuickDeSettings,
    samples: Vec<String>,
) -> Result<ReadsCompareChanged> {
    let omnibus = settings.reduced.is_some();
    let cut = &settings.cutoffs;
    let found = |row: &Row| {
        row.1.is_some_and(|p| p < cut.padj)
            && (omnibus || row.0.is_some_and(|fc| fc.abs() > cut.lfc))
    };
    let near = |row: Option<&Row>| {
        row.is_some_and(|(fc, p)| {
            p.is_some_and(|p| p < 2. * cut.padj)
                && (omnibus || fc.is_some_and(|fc| fc.abs() > 0.75 * cut.lfc))
        })
    };
    let mut comparisons = Vec::new();
    let mut table = String::from(
        "comparison\tgene\tlog2fc_quick\tpadj_quick\tlog2fc_pipeline\tpadj_pipeline\tchanged_quick\tchanged_pipeline\n",
    );
    for output in &settings.outputs {
        let file = format!("{}.csv", output.name);
        let quick = read_results(
            &project.join(route_folder(ReadsRoute::Quick)).join(&file),
            &settings.gene,
        )?;
        let full = read_results(
            &project.join(route_folder(ReadsRoute::Pipeline)).join(&file),
            &settings.gene,
        )?;
        let (mut both, mut only_quick, mut only_pipeline, mut near_cutoff) = (0, 0, 0, 0);
        let mut fold_changes = Vec::new();
        let genes: BTreeSet<&String> = quick.keys().chain(full.keys()).collect();
        for gene in genes {
            let q = quick.get(gene);
            let p = full.get(gene);
            let (fq, fp) = (q.is_some_and(found), p.is_some_and(found));
            match (fq, fp) {
                (true, true) => {
                    both += 1;
                    if let (Some((Some(a), _)), Some((Some(b), _))) = (q, p) {
                        fold_changes.push((*a, *b));
                    }
                }
                (true, false) => {
                    only_quick += 1;
                    near_cutoff += usize::from(near(p));
                }
                (false, true) => {
                    only_pipeline += 1;
                    near_cutoff += usize::from(near(q));
                }
                (false, false) => continue,
            }
            let cell = |v: Option<f64>| v.map(|v| v.to_string()).unwrap_or_default();
            let _ = writeln!(
                table,
                "{}\t{gene}\t{}\t{}\t{}\t{}\t{fq}\t{fp}",
                output.name,
                cell(q.and_then(|r| r.0)),
                cell(q.and_then(|r| r.1)),
                cell(p.and_then(|r| r.0)),
                cell(p.and_then(|r| r.1)),
            );
        }
        comparisons.push(ReadsCompareComparison {
            name: output.name.clone(),
            label: comparison_label(output),
            both,
            only_quick,
            only_pipeline,
            near_cutoff,
            fold_change_correlation: pearson(&fold_changes),
        });
    }
    crate::files::write_atomic(&project.join(CHANGED_TABLE), table.as_bytes())?;
    Ok(ReadsCompareChanged {
        comparisons,
        samples,
        method: settings.method.label().into(),
    })
}

/// "KO against WT", when the output's contrast names two groups.
fn comparison_label(output: &sandhill_proto::QuickDeOutput) -> Option<String> {
    match &output.contrast {
        sandhill_proto::QuickDeContrast::Levels { higher, lower, .. } => {
            Some(format!("{higher} against {lower}"))
        }
        _ => None,
    }
}

// ---- The report's paragraph ------------------------------------------------

fn agree(r: f64) -> String {
    format!("{r:.2}")
}

/// The comparison's paragraph for the report's methods, when ticked: the
/// other way named, how closely each sample's two counts agree, and the
/// changed genes both ways once compared.
/// The two countings' picture, for the report that has their paragraph.
pub(crate) fn report_figure(project: &Path, analysis: &GuidedAnalysis) -> Option<GuidedFigure> {
    if !analysis.reads.as_ref()?.compare_in_report {
        return None;
    }
    comparison(project, None).ok().flatten()?.figure
}

pub(crate) fn report_paragraph(project: &Path, analysis: &GuidedAnalysis) -> Option<String> {
    let reads = analysis.reads.as_ref()?;
    if !reads.compare_in_report {
        return None;
    }
    let compared = comparison(project, None).ok().flatten()?;
    Some(paragraph(&compared))
}

/// The paragraph's words, from the comparison.
fn paragraph(compared: &ReadsComparison) -> String {
    let quick_tools = match (&compared.quick_fastp, &compared.quick_salmon) {
        (Some(fastp), Some(salmon)) => format!("fastp {fastp} and Salmon {salmon}"),
        (None, Some(salmon)) => format!("fastp and Salmon {salmon}"),
        _ => "fastp and Salmon".into(),
    };
    let reference = compared.reference.clone().unwrap_or_default();
    let other = if compared.pipeline.in_use {
        format!(
            "The same reads were also counted with {quick_tools} against the {reference} transcripts."
        )
    } else {
        format!(
            "The same reads were also counted with {}, its default settings, STAR aligning them to the genome and Salmon counting from the alignments.",
            compared.pipeline_release
        )
    };
    let mut text = format!("Two ways of counting. {other}");
    if let (Some(low), Some(high)) = (
        compared.genes.correlation_low,
        compared.genes.correlation_high,
    ) {
        let range = if agree(low) == agree(high) {
            format!("{} between their logs in every sample", agree(low))
        } else {
            format!("{} to {} between their logs", agree(low), agree(high))
        };
        if low >= 0.95 {
            let _ = write!(
                text,
                " Each sample’s two counts agreed closely (a correlation of {range})."
            );
        } else {
            let _ = write!(
                text,
                " Each sample’s two counts had a correlation of {range}."
            );
        }
    }
    if let Some(changed) = &compared.changed {
        let (quick, full) = (
            "fastp and Salmon",
            compared
                .pipeline_release
                .split(' ')
                .next()
                .unwrap_or("nf-core/rnaseq"),
        );
        for c in &changed.comparisons {
            let near = if c.near_cutoff * 2 > c.only_quick + c.only_pipeline {
                ", most near the cut-off"
            } else {
                ""
            };
            let which = c
                .label
                .as_deref()
                .map(|label| format!(" ({label})"))
                .unwrap_or_default();
            let _ = write!(
                text,
                " With the same groups and settings{which}, {} genes changed both ways, {} only with {quick} and {} only with {full}{near}.",
                thousands(c.both),
                thousands(c.only_quick),
                thousands(c.only_pipeline)
            );
        }
    }
    text
}

/// 1198 as "1,198" (the quick analyses' own).
pub(crate) fn thousands(n: usize) -> String {
    crate::quick::run::thousands(n as u64)
}

#[cfg(test)]
mod tests;
