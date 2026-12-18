//! Read quality for the full pipeline, from the per-sample files nf-core
//! publishes: STAR's report, Trim Galore's, Picard's duplicates, RSeQC's
//! read distribution and strand check, Qualimap's coverage, and Salmon's
//! transcript estimates for the ribosomal and mitochondrial shares. The
//! share STAR aligned replaces the quick count's share counted, which isn't
//! comparable. The cutoffs are proposals for Juanjose to judge.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;
use sandhill_proto::{
    GuidedAnalysis, GuidedStep, PIPELINE_MULTIQC, PIPELINE_RESULTS, ReadsQuality,
    ReadsQualityCheckKind as Kind, ReadsQualitySample, ReadsRoute,
};

use super::{QUALITY, Work};
use crate::quick::reads::summary::{self, Markers, library_label};

pub(crate) const TABLE: &str = "results/pipeline/read_quality.tsv";
/// Qualimap's coverage along genes, one row per sample and position.
pub(crate) const COVERAGE: &str = "results/pipeline/coverage_along_genes.tsv";
/// Where the Guide keeps every step's figures; the full pipeline's are
/// named `pipeline-…` beside the quick count's.
const FIGURES_FOLDER: &str = "results/figures";
const FIGURES: &[(&str, &str)] = &[
    ("read-pairs-per-sample", "Read pairs per sample"),
    ("ribosomal-rna", "Reads on ribosomal RNA genes"),
    ("where-reads-fall", "Where the reads fall"),
    ("coverage-along-genes", "Coverage along genes"),
];
const PLOTS: &str = include_str!("../../../../assets/quick/pipeline-read-quality.R");

fn results(project: &Path) -> PathBuf {
    project.join(PIPELINE_RESULTS)
}

fn read(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok()
}

fn number(text: &str) -> Option<f64> {
    text.trim()
        .trim_end_matches('%')
        .replace(',', "")
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite())
}

/// STAR's `Log.final.out`: input reads, uniquely aligned and multi-mapped shares.
pub(crate) struct Star {
    pub input: Option<u64>,
    pub unique: Option<f64>,
    pub multi: Option<f64>,
}

pub(crate) fn star(project: &Path, sample: &str) -> Option<Star> {
    let text = read(
        &results(project)
            .join("star_salmon/log")
            .join(format!("{sample}.Log.final.out")),
    )?;
    let value = |label: &str| {
        text.lines().find_map(|line| {
            let (name, value) = line.split_once('|')?;
            (name.trim() == label).then(|| number(value)).flatten()
        })
    };
    Some(Star {
        input: value("Number of input reads").map(|n| n as u64),
        unique: value("Uniquely mapped reads %"),
        multi: value("% of reads mapped to multiple loci"),
    })
}

/// Trim Galore's report, read as nf-core reads it: the reads (pairs)
/// processed, less those removed for being too short.
fn trimmed(project: &Path, sample: &str, paired: bool) -> Option<(u64, u64)> {
    let name = if paired {
        format!("{sample}_2.fastq.gz_trimming_report.txt")
    } else {
        format!("{sample}.fastq.gz_trimming_report.txt")
    };
    let text = read(&results(project).join("trimgalore").join(name))?;
    trimmed_report(&text)
}

pub(super) fn trimmed_report(text: &str) -> Option<(u64, u64)> {
    let mut total = None;
    let mut removed = 0_u64;
    for line in text.lines() {
        if let Some(head) = line.trim().strip_suffix("sequences processed in total") {
            total = number(head).map(|n| n as u64);
        }
        if let Some((_, rest)) = line.split_once("shorter than the length cutoff")
            && let Some((_, value)) = rest.split_once(':')
        {
            removed = value
                .split_whitespace()
                .next()
                .and_then(number)
                .map_or(0, |n| n as u64);
        }
    }
    let total = total?;
    Some((total, total.saturating_sub(removed)))
}

/// Picard's share of duplicated reads, 0 to 100.
fn duplicated(project: &Path, sample: &str) -> Option<f64> {
    let text = read(
        &results(project)
            .join("star_salmon/picard_metrics")
            .join(format!(
                "{sample}.markdup.sorted.MarkDuplicates.metrics.txt"
            )),
    )?;
    let mut lines = text
        .lines()
        .skip_while(|line| !line.starts_with("## METRICS CLASS"))
        .skip(1);
    let header: Vec<&str> = lines.next()?.split('\t').collect();
    let values: Vec<&str> = lines.next()?.split('\t').collect();
    let at = header
        .iter()
        .position(|column| *column == "PERCENT_DUPLICATION")?;
    values
        .get(at)
        .and_then(|value| number(value))
        .map(|n| n * 100.)
}

/// RSeQC's read distribution: shares in exons, introns and between genes.
fn distribution(project: &Path, sample: &str) -> Option<(f64, f64, f64)> {
    let text = read(
        &results(project)
            .join("star_salmon/rseqc/read_distribution")
            .join(format!("{sample}.read_distribution.txt")),
    )?;
    let mut total = None;
    let mut assigned = None;
    let mut groups = HashMap::new();
    for line in text.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        match words.as_slice() {
            ["Total", "Tags", n] => total = number(n),
            ["Total", "Assigned", "Tags", n] => assigned = number(n),
            [group, _, tags, _] => {
                if let Some(tags) = number(tags) {
                    groups.insert((*group).to_owned(), tags);
                }
            }
            _ => {}
        }
    }
    let total = total.filter(|n| *n > 0.)?;
    let group = |name: &str| groups.get(name).copied().unwrap_or(0.);
    let exonic = group("CDS_Exons") + group("5'UTR_Exons") + group("3'UTR_Exons");
    let intronic = group("Introns");
    let outside = (total - assigned?).max(0.) + group("TSS_up_10kb") + group("TES_down_10kb");
    Some((
        100. * exonic / total,
        100. * intronic / total,
        100. * outside / total,
    ))
}

/// RSeQC's strand check, as forward, reverse or unstranded.
fn strand(project: &Path, sample: &str) -> Option<&'static str> {
    let text = read(
        &results(project)
            .join("star_salmon/rseqc/infer_experiment")
            .join(format!("{sample}.infer_experiment.txt")),
    )?;
    let fraction = |patterns: &[&str]| {
        text.lines().find_map(|line| {
            let (name, value) = line.rsplit_once(':')?;
            patterns
                .iter()
                .any(|pattern| name.contains(pattern))
                .then(|| number(value))
                .flatten()
        })
    };
    let sense = fraction(&["\"1++,1--,2+-,2-+\"", "\"++,--\""])?;
    let antisense = fraction(&["\"1+-,1-+,2++,2--\"", "\"+-,-+\""])?;
    let known = sense + antisense;
    (known > 0.).then_some(())?;
    Some(if sense / known > 0.8 {
        "forward"
    } else if antisense / known > 0.8 {
        "reverse"
    } else if (sense - antisense).abs() / known < 0.1 {
        "unstranded"
    } else {
        return None;
    })
}

fn salmon_strand(code: &str) -> Option<&'static str> {
    if code.ends_with("SF") {
        Some("forward")
    } else if code.ends_with("SR") {
        Some("reverse")
    } else if code.ends_with('U') {
        Some("unstranded")
    } else {
        None
    }
}

/// Qualimap's coverage along genes, 5' to 3' (1 is even).
fn coverage(project: &Path, sample: &str) -> Option<f64> {
    let text = read(
        &results(project)
            .join("star_salmon/qualimap")
            .join(sample)
            .join("rnaseq_qc_results.txt"),
    )?;
    text.lines().find_map(|line| {
        let (name, value) = line.split_once('=')?;
        (name.trim() == "5'-3' bias")
            .then(|| number(value))
            .flatten()
    })
}

/// Qualimap's coverage along genes: position (0 to 100, 5' to 3') and coverage.
fn coverage_profile(project: &Path, sample: &str) -> Vec<(f64, f64)> {
    let Some(text) = read(
        &results(project)
            .join("star_salmon/qualimap")
            .join(sample)
            .join("raw_data_qualimapReport/coverage_profile_along_genes_(total).txt"),
    ) else {
        return Vec::new();
    };
    text.lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| {
            let mut fields = line.split('\t');
            Some((number(fields.next()?)?, number(fields.next()?)?))
        })
        .collect()
}

/// The numbers the running page shows per sample.
pub(crate) struct Numbers {
    pub reads: Option<u64>,
    pub percent_aligned: Option<f64>,
    pub counted: bool,
}

pub(crate) fn sample_numbers(project: &Path, work: &Work) -> HashMap<String, Numbers> {
    let counted: BTreeSet<String> = super::state::handover_samples(project)
        .into_iter()
        .collect();
    work.samples
        .iter()
        .map(|sample| {
            let star = star(project, &sample.name);
            let reads = trimmed(project, &sample.name, sample.paired)
                .map(|(total, _)| total)
                .or_else(|| star.as_ref().and_then(|star| star.input));
            (
                sample.name.clone(),
                Numbers {
                    reads,
                    percent_aligned: star.and_then(|star| star.unique),
                    counted: counted.contains(&sample.name),
                },
            )
        })
        .collect()
}

pub(super) fn sample_quality(
    project: &Path,
    name: &str,
    paired: bool,
    markers: Option<&Markers>,
) -> ReadsQualitySample {
    let star = star(project, name);
    let trim = trimmed(project, name, paired);
    let salmon = summary::salmon_info(&results(project).join("star_salmon").join(name));
    let library_type = salmon.library_type();
    let checked = strand(project, name);
    let distribution = distribution(project, name);
    let (percent_ribosomal, percent_mitochondrial) = markers
        .and_then(|markers| {
            markers
                .shares(
                    &results(project)
                        .join("star_salmon")
                        .join(name)
                        .join("quant.sf"),
                )
                .ok()
        })
        .unwrap_or_default();
    let (reads, kept) = match trim {
        Some((total, kept)) => (Some(total), Some(kept)),
        None => (None, star.as_ref().and_then(|star| star.input)),
    };
    ReadsQualitySample {
        cells: None,
        sample: name.to_owned(),
        paired,
        reads,
        kept,
        counted: None,
        percent_kept: reads
            .zip(kept)
            .filter(|(reads, _)| *reads > 0)
            .map(|(reads, kept)| 100. * kept as f64 / reads as f64),
        percent_counted: None,
        library_type_label: library_type
            .as_deref()
            .map(library_label)
            .map(str::to_owned),
        library_type_confirmed: library_type
            .as_deref()
            .and_then(salmon_strand)
            .zip(checked)
            .map(|(guess, check)| guess == check),
        library_type,
        percent_duplicated: duplicated(project, name),
        percent_ribosomal,
        percent_mitochondrial,
        percent_aligned: star.as_ref().and_then(|star| star.unique),
        percent_multimapped: star.as_ref().and_then(|star| star.multi),
        percent_exonic: distribution.map(|d| d.0),
        percent_intronic: distribution.map(|d| d.1),
        percent_intergenic: distribution.map(|d| d.2),
        coverage_bias: coverage(project, name),
    }
}

/// A range's ends, as the drawings show them: "84% to 93%".
fn whole_percent(n: f64) -> String {
    format!("{n:.0}%")
}

/// The full pipeline's quality review: the share of the kept reads aligned
/// to one place, in whole percents, with RSeQC's word on the library type
/// and the reads between genes (`summary::review_within` writes it).
const FULL: summary::Measure = summary::Measure {
    route: ReadsRoute::Pipeline,
    kind: Kind::Aligned,
    of: |s| s.percent_aligned,
    shown: whole_percent,
    summary: "uniquely aligned",
    pass: ("Uniquely aligned", "at least"),
    low: "of the kept reads aligned to one place in the genome",
    ribosomal: (
        "its reads",
        "The depletion or poly-A selection didn't work well for this sample.",
    ),
    pipeline: true,
    table: TABLE,
};

/// The summary sentence and checks, with the proposed cutoffs: uniquely
/// aligned usually at least 70%, a warning under 50%, the organism asked under
/// 30%; a warning when more than one read in five lands between genes; the
/// others as the quick count's.
#[cfg(test)]
pub(crate) fn make_quality(
    samples: Vec<ReadsQualitySample>,
    report: Option<String>,
) -> ReadsQuality {
    summary::review_within(samples, report, &FULL, &HashMap::new())
}

/// The files Read quality reads for one sample besides its Salmon folder
/// (`star_salmon/<sample>/`), project-relative: what an experiment's
/// analysis made from a run copies of each of its samples
/// (`docs/design/experiment-groups-plan.md`, section 3.4). The alignments
/// and coverage tracks stay in the run.
pub(crate) fn sample_files(sample: &str) -> Vec<String> {
    let star = format!("{PIPELINE_RESULTS}/star_salmon");
    vec![
        format!("{star}/log/{sample}.Log.final.out"),
        format!("{star}/picard_metrics/{sample}.markdup.sorted.MarkDuplicates.metrics.txt"),
        format!("{star}/rseqc/read_distribution/{sample}.read_distribution.txt"),
        format!("{star}/rseqc/infer_experiment/{sample}.infer_experiment.txt"),
        format!("{star}/qualimap/{sample}/rnaseq_qc_results.txt"),
        format!(
            "{star}/qualimap/{sample}/raw_data_qualimapReport/coverage_profile_along_genes_(total).txt"
        ),
        format!("{PIPELINE_RESULTS}/trimgalore/{sample}.fastq.gz_trimming_report.txt"),
        format!("{PIPELINE_RESULTS}/trimgalore/{sample}_1.fastq.gz_trimming_report.txt"),
        format!("{PIPELINE_RESULTS}/trimgalore/{sample}_2.fastq.gz_trimming_report.txt"),
    ]
}

/// Each sample's Salmon folder, project-relative.
pub(crate) fn salmon_folder(sample: &str) -> String {
    format!("{PIPELINE_RESULTS}/star_salmon/{sample}")
}

/// Measures every sample in the handed-over table and writes the table file.
pub(crate) fn measure(
    project: &Path,
    work: &Work,
    annotation: Option<&Path>,
    rscript: Option<&Path>,
) -> Result<ReadsQuality> {
    let counted: BTreeSet<String> = super::state::handover_samples(project)
        .into_iter()
        .collect();
    let samples = work
        .samples
        .iter()
        .filter(|sample| counted.contains(&sample.name))
        .map(|sample| (sample.name.clone(), sample.paired))
        .collect();
    measure_samples(project, samples, annotation, rscript)
}

/// Measures the samples named, each with whether it is paired-end, from
/// the project's own copies of the pipeline's files, and writes the table
/// file, the figures and the saved measurements.
pub(crate) fn measure_samples(
    project: &Path,
    samples: Vec<(String, bool)>,
    annotation: Option<&Path>,
    rscript: Option<&Path>,
) -> Result<ReadsQuality> {
    let markers = annotation.and_then(|path| Markers::read(path).ok());
    let rows = samples
        .iter()
        .map(|(name, paired)| sample_quality(project, name, *paired, markers.as_ref()))
        .collect();
    let report = project
        .join(PIPELINE_MULTIQC)
        .is_file()
        .then(|| PIPELINE_MULTIQC.to_owned());
    let experiments = crate::quick::reads::experiments::of_project(project);
    let mut quality = summary::review_within(rows, report, &FULL, &experiments);
    let card = crate::quick::folder::card(project)?;
    let labels: HashMap<String, String> = card
        .factors
        .as_ref()
        .and_then(|factors| factors.value.first())
        .into_iter()
        .flat_map(|factor| &factor.assignments)
        .map(|(sample, group)| (sample.clone(), group.replace(['\r', '\n', '\t'], " ")))
        .collect();
    let mut table = String::from(
        "sample\tpaired\treads\tkept\tpercent_kept\tpercent_aligned\tpercent_multimapped\tlibrary_type\tlibrary_type_confirmed\tpercent_duplicated\tpercent_ribosomal\tpercent_mitochondrial\tpercent_exonic\tpercent_intronic\tpercent_intergenic\tcoverage_bias\tgroup\n",
    );
    fn cell(n: Option<impl ToString>) -> String {
        n.map(|n| n.to_string()).unwrap_or_default()
    }
    for row in &quality.samples {
        let _ = writeln!(
            table,
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            row.sample,
            row.paired,
            cell(row.reads),
            cell(row.kept),
            cell(row.percent_kept),
            cell(row.percent_aligned),
            cell(row.percent_multimapped),
            row.library_type.as_deref().unwrap_or(""),
            cell(row.library_type_confirmed),
            cell(row.percent_duplicated),
            cell(row.percent_ribosomal),
            cell(row.percent_mitochondrial),
            cell(row.percent_exonic),
            cell(row.percent_intronic),
            cell(row.percent_intergenic),
            cell(row.coverage_bias),
            labels.get(&row.sample).map_or("", String::as_str),
        );
    }
    crate::files::write_atomic(&project.join(TABLE), table.as_bytes())?;
    let mut profile = String::from("sample\tposition\tcoverage\n");
    for row in &quality.samples {
        for (position, value) in coverage_profile(project, &row.sample) {
            let _ = writeln!(profile, "{}\t{position}\t{value}", row.sample);
        }
    }
    crate::files::write_atomic(&project.join(COVERAGE), profile.as_bytes())?;
    match rscript {
        Some(rscript) => match figures(project, rscript) {
            Ok((figures, notes)) => {
                quality.figures = figures;
                quality.figure_notes = notes;
            }
            Err(error) => quality.figure_notes = skipped(&format!("{error}")),
        },
        None => {
            quality.figure_notes = skipped(
                "Drawing them needs R: the analysis's, Sandhill's counting R, or one on this server.",
            )
        }
    }
    crate::files::write_atomic(
        &project.join(QUALITY),
        &serde_json::to_vec_pretty(&quality)?,
    )?;
    Ok(quality)
}

fn skipped(reason: &str) -> Vec<String> {
    FIGURES
        .iter()
        .map(|(_, label)| format!("{label} skipped. {reason}"))
        .collect()
}

/// The four figures, drawn by base R without the person's R libraries.
fn figures(
    project: &Path,
    rscript: &Path,
) -> Result<(Vec<sandhill_proto::GuidedFigure>, Vec<String>)> {
    let out = project.join(FIGURES_FOLDER);
    fs::create_dir_all(&out)?;
    let temp = tempfile::tempdir_in(&out)?;
    // Longer than Rscript's -e takes, so it runs from a file.
    let program = temp.path().join("pipeline-read-quality.R");
    fs::write(&program, PLOTS)?;
    let status = std::process::Command::new(rscript)
        .arg("--vanilla")
        .arg(&program)
        .args([TABLE, COVERAGE])
        .arg(temp.path())
        .env_remove("R_HOME")
        .env_remove("R_LIBS")
        .env_remove("R_LIBS_USER")
        .env_remove("R_LIBS_SITE")
        .current_dir(project)
        .status()?;
    let mut figures = Vec::new();
    let mut notes = Vec::new();
    for (stem, label) in FIGURES {
        let source = temp.path().join(format!("{stem}.png"));
        let name = format!("pipeline-{stem}.png");
        if source.is_file() {
            fs::rename(&source, out.join(&name))?;
            figures.push(sandhill_proto::GuidedFigure {
                file: format!("{FIGURES_FOLDER}/{name}"),
                label: (*label).into(),
                plot: None,
                table: None,
            });
        } else {
            let reason = if status.success() {
                "the needed measurements are missing."
            } else {
                "R stopped while drawing it."
            };
            notes.push(format!("{label} skipped because {reason}"));
        }
    }
    Ok((figures, notes))
}

/// The saved measurements, for `pipeline_quality`.
pub(crate) fn saved(project: &Path) -> Option<ReadsQuality> {
    let mut quality: ReadsQuality =
        serde_json::from_slice(&fs::read(project.join(QUALITY)).ok()?).ok()?;
    for check in &mut quality.checks {
        if check.kind == Kind::Aligned
            && let Some(text) = updated_alignment_wording(&check.text)
        {
            check.text = text;
        }
    }
    quality.multiqc_report = quality
        .multiqc_report
        .filter(|file| project.join(file).is_file());
    Some(quality)
}

/// Updates passing alignment checks saved by older versions.
pub(in crate::quick) fn updated_alignment_wording(text: &str) -> Option<String> {
    let (range, cutoff) = text
        .strip_prefix("Uniquely aligned: ")?
        .strip_suffix(" in every sample.")?
        .rsplit_once(", above ")?;
    matches!(cutoff, "50%" | "70%")
        .then(|| format!("Uniquely aligned: {range}, at least {cutoff} in every sample."))
}

/// The report's methods, from the run's record.
pub(in crate::quick) fn methods(analysis: &GuidedAnalysis, done: &[&GuidedStep]) -> Option<String> {
    let reads = analysis.reads.as_ref()?;
    let record = reads.pipeline.as_ref()?;
    let reference = &record.reference;
    let name = reference.organism_name();
    let source = match &reference.origin {
        sandhill_proto::ReadsReferenceOrigin::Files { fingerprint, .. } => {
            format!("the user-supplied {name} genome (SHA-256 {fingerprint})")
        }
        _ => format!(
            "the {name} genome {} ({} release {})",
            reference.genome,
            reference.origin.provider(),
            reference.release
        ),
    };
    let container = record
        .container
        .as_ref()
        .map_or_else(String::new, |system| {
            format!(
                " in {}{} containers",
                system.kind.name(),
                system
                    .version
                    .as_deref()
                    .map(|v| format!(" {v}"))
                    .unwrap_or_default()
            )
        });
    let short: String = record.commit.chars().take(7).collect();
    // The counts route's methods: nf-core/rnaseq's record.
    let pin = super::nf_core::RNASEQ.pin();
    let mut text = format!(
        "Reads were processed with {} {} (commit {short}) with nf-core's default settings, using Nextflow {}{container}. Trim Galore trimmed the reads, STAR {} aligned them to {source}, and Salmon {} quantified transcripts from the alignments; tximport summed transcript estimates to genes using length-scaled TPM. Gene counts are estimates rounded to whole numbers. Software versions and the exact parameters are in results/pipeline/pipeline_info.",
        record.name, record.release, record.nextflow_version, pin.star_version, pin.salmon_version,
    );
    if let Some(quality) = analysis
        .steps
        .iter()
        .find(|step| step.id == sandhill_proto::GuidedStepId::ReadQuality)
        .and_then(|step| serde_json::from_value::<ReadsQuality>(step.facts.clone()).ok())
        .filter(|quality| quality.route == ReadsRoute::Pipeline)
    {
        let libraries = quality
            .samples
            .iter()
            .map(|row| {
                let size = row.reads.map_or_else(
                    || "input depth unavailable".into(),
                    |reads| {
                        format!(
                            "{reads} {}",
                            if row.paired { "read pairs" } else { "reads" }
                        )
                    },
                );
                let kind = row
                    .library_type
                    .as_deref()
                    .map(library_label)
                    .unwrap_or("library type unavailable");
                format!("{} ({size}, {kind})", row.sample)
            })
            .collect::<Vec<_>>()
            .join(", ");
        let _ = write!(text, " The input libraries were {libraries}.");
    }
    let mut excluded = BTreeMap::new();
    for left in done.iter().flat_map(|step| &step.left_out) {
        excluded.insert(left.sample.as_str(), left.reason.as_str());
    }
    let counted: BTreeSet<&str> = record.samples.iter().map(String::as_str).collect();
    for sample in &reads.selection.samples {
        if !counted.contains(sample.name.as_str()) {
            excluded.entry(&sample.name).or_insert(if sample.included {
                "the pipeline did not count it"
            } else {
                "left out in Your reads"
            });
        }
    }
    if !excluded.is_empty() {
        let names = excluded
            .into_iter()
            .map(|(sample, reason)| format!("{sample} ({reason})"))
            .collect::<Vec<_>>();
        let _ = write!(text, " Samples left out were {}.", names.join(", "));
    }
    // An experiment's analysis made from a run of several: where its
    // samples were counted, and its own adding up.
    if let Some(counted_in) = reads.counted_in.as_deref() {
        let _ = write!(
            text,
            " {} The adding up is in {}.",
            crate::quick::reads::experiments::analyses::methods_sentence(counted_in),
            crate::quick::reads::experiments::adding::SCRIPT
        );
    }
    text.push_str(" Please cite nf-core/rnaseq (doi:10.5281/zenodo.1400710), the nf-core framework (Ewels et al., Nat Biotechnol 2020) and the tools in the pipeline's CITATIONS.md.");
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sandhill_proto::GuidedOutcome;

    fn row(sample: &str, reads: u64, aligned: f64, between: f64, code: &str) -> ReadsQualitySample {
        ReadsQualitySample {
            sample: sample.into(),
            paired: true,
            reads: Some(reads),
            kept: Some(reads),
            percent_kept: Some(100.),
            library_type: Some(code.into()),
            library_type_label: Some(library_label(code).into()),
            library_type_confirmed: Some(true),
            percent_aligned: Some(aligned),
            percent_intergenic: Some(between),
            ..ReadsQualitySample::default()
        }
    }

    #[test]
    fn the_checks_use_the_drawn_words() {
        let mut rows = vec![
            row("WT_1", 30_800_000, 92.8, 4.1, "ISR"),
            row("WT_2", 28_100_000, 84.2, 6.3, "ISR"),
            row("KO_3", 34_200_000, 88.0, 5.0, "ISR"),
        ];
        rows[2].percent_ribosomal = Some(23.8);
        let report = make_quality(rows, None);
        let texts: Vec<_> = report.checks.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(
            texts,
            [
                "Uniquely aligned: 84% to 93%, at least 70% in every sample.",
                "Reads per sample: none under a third of the median (30.8 million).",
                "Library type: paired-end, stranded (reverse), the same in every sample; RSeQC agrees with nf-core's guess.",
                "Between genes: 4% to 6% of the reads, under one in five in every sample.",
                "KO_3: 23.8% of its reads are on ribosomal RNA genes, above 20%. The depletion or poly-A selection didn't work well for this sample.",
            ]
        );
        // Between 50% and 70%, the line drawn is 50%.
        let report = make_quality(vec![row("WT_1", 30, 61.4, 4., "ISR")], None);
        assert_eq!(
            report.checks[0].text,
            "Uniquely aligned: 61%, at least 50% in every sample."
        );
    }

    #[test]
    fn alignment_at_each_cutoff_passes_with_inclusive_wording() {
        for cutoff in [50, 70] {
            let report = make_quality(vec![row("A", 30, f64::from(cutoff), 4., "ISR")], None);
            let check = report
                .checks
                .iter()
                .find(|check| check.kind == Kind::Aligned)
                .unwrap();
            assert_eq!(check.outcome, GuidedOutcome::Pass);
            assert_eq!(
                check.text,
                format!("Uniquely aligned: {cutoff}%, at least {cutoff}% in every sample.")
            );
        }
    }

    #[test]
    fn saved_alignment_checks_use_inclusive_wording_when_read_or_reported() {
        let dir = crate::quick::test_common::tempdir().unwrap();
        let path = dir.path().join(QUALITY);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut quality = make_quality(vec![row("A", 30, 70., 4., "ISR")], None);
        quality.checks[0].text = "Uniquely aligned: 70%, above 70% in every sample.".into();
        fs::write(&path, serde_json::to_vec(&quality).unwrap()).unwrap();

        let expected = "Uniquely aligned: 70%, at least 70% in every sample.";
        assert_eq!(saved(dir.path()).unwrap().checks[0].text, expected);

        let mut analysis = crate::quick::reads::counts::tests::analysis();
        let step = analysis
            .steps
            .iter_mut()
            .find(|step| step.id == sandhill_proto::GuidedStepId::ReadQuality)
            .unwrap();
        summary::record_step(step, &quality).unwrap();
        let report = crate::quick::guided::report_text(&analysis, "2026-12-05");
        assert!(report.contains(expected), "{report}");
    }

    #[test]
    fn the_proposed_cutoffs_name_the_samples() {
        let report = make_quality(
            vec![
                row("WT_1", 120, 91., 5., "ISR"),
                row("WT_2", 120, 88., 6., "ISR"),
                row("KO_1", 120, 49.9, 21., "ISR"),
                row("KO_2", 30, 29., 3., "ISR"),
            ],
            None,
        );
        assert_eq!(report.route, ReadsRoute::Pipeline);
        assert!(report.summary.starts_with("4 samples; 30 to 120 read pairs per sample; 29% to 91% uniquely aligned; all paired-end, stranded (reverse)."), "{}", report.summary);
        let warnings: Vec<_> = report
            .checks
            .iter()
            .filter(|check| check.outcome == GuidedOutcome::Warning)
            .map(|check| (check.kind, check.sample.clone().unwrap()))
            .collect();
        assert_eq!(
            warnings,
            vec![
                (Kind::Aligned, "KO_1".to_owned()),
                (Kind::Intergenic, "KO_1".to_owned()),
                (Kind::Aligned, "KO_2".to_owned()),
                (Kind::ReadDepth, "KO_2".to_owned()),
            ]
        );
        assert!(
            report
                .checks
                .iter()
                .any(|c| c.text.contains("right organism"))
        );
        assert!(
            report
                .checks
                .iter()
                .any(|c| c.text.contains("RSeQC agrees with nf-core's guess"))
        );
    }
}
