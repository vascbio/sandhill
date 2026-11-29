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
    GuidedAnalysis, GuidedOutcome, GuidedStep, PIPELINE_MULTIQC, PIPELINE_RESULTS, ReadsQuality,
    ReadsQualityCheck, ReadsQualityCheckKind as Kind, ReadsQualitySample, ReadsRoute,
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

fn median(values: impl Iterator<Item = f64>) -> Option<f64> {
    let mut values: Vec<_> = values.collect();
    values.sort_by(f64::total_cmp);
    let n = values.len();
    (n > 0).then(|| (values[(n - 1) / 2] + values[n / 2]) / 2.)
}

fn range(values: impl Iterator<Item = f64>) -> Option<(f64, f64)> {
    values
        .map(|n| (n, n))
        .reduce(|(lo, hi), (n, _)| (lo.min(n), hi.max(n)))
}

fn read_number(n: f64) -> String {
    if n >= 1_000_000. {
        format!("{:.1} million", n / 1_000_000.)
    } else {
        format!("{n:.0}")
    }
}

fn percent(n: f64) -> String {
    format!("{n:.1}%")
}

/// A range's ends, as the drawings show them: "84% to 93%".
fn whole_percent(n: f64) -> String {
    format!("{n:.0}%")
}

fn across((lo, hi): (f64, f64), display: impl Fn(f64) -> String) -> String {
    let (left, right) = (display(lo), display(hi));
    if left == right {
        left
    } else {
        format!("{left} to {right}")
    }
}

/// The summary sentence and checks, with the proposed cutoffs: uniquely
/// aligned usually above 70%, a warning under 50%, the organism asked under
/// 30%; a warning when more than one read in five lands between genes; the
/// others as the quick count's.
pub(crate) fn make_quality(
    samples: Vec<ReadsQualitySample>,
    report: Option<String>,
) -> ReadsQuality {
    let depth = || samples.iter().filter_map(|s| s.reads.map(|n| n as f64));
    let aligned = || samples.iter().filter_map(|s| s.percent_aligned);
    let median_reads = median(depth());
    let mut types = BTreeMap::new();
    for row in &samples {
        if let Some(code) = row.library_type.as_deref() {
            *types.entry(code).or_insert(0_usize) += 1;
        }
    }
    let common = types.keys().next().filter(|_| types.len() == 1).copied();
    let mut parts = vec![format!(
        "{} {}",
        samples.len(),
        if samples.len() == 1 {
            "sample"
        } else {
            "samples"
        }
    )];
    if let Some(reads) = range(depth()).filter(|_| depth().count() == samples.len()) {
        let unit = if samples.iter().all(|s| s.paired) {
            "read pairs"
        } else {
            "reads or read pairs"
        };
        parts.push(format!("{} {unit} per sample", across(reads, read_number)));
    }
    let aligned_range = range(aligned()).filter(|_| aligned().count() == samples.len());
    if let Some(r) = aligned_range {
        parts.push(format!("{} uniquely aligned", across(r, whole_percent)));
    }
    if let Some(code) = common.filter(|_| samples.iter().all(|s| s.library_type.is_some())) {
        parts.push(format!("all {}", library_label(code)));
    }
    let summary = format!("{}.", parts.join("; "));
    let mut checks = Vec::new();
    let mut add = |kind, sample: Option<&str>, text: String| {
        checks.push(ReadsQualityCheck {
            kind,
            outcome: if sample.is_some() {
                GuidedOutcome::Warning
            } else {
                GuidedOutcome::Pass
            },
            sample: sample.map(str::to_owned),
            text,
        });
    };
    if let Some(r) = aligned_range.filter(|(lo, _)| *lo >= 50.) {
        let line = if r.0 >= 70. { 70 } else { 50 };
        add(
            Kind::Aligned,
            None,
            format!(
                "Uniquely aligned: {}, above {line}% in every sample.",
                across(r, whole_percent)
            ),
        );
    }
    if let Some(median) = median_reads
        .filter(|median| depth().count() == samples.len() && depth().all(|n| n >= median / 3.))
    {
        add(
            Kind::ReadDepth,
            None,
            format!(
                "Reads per sample: none under a third of the median ({}).",
                read_number(median)
            ),
        );
    }
    if let Some(code) = common.filter(|_| samples.iter().all(|s| s.library_type.is_some())) {
        let checked = if samples
            .iter()
            .all(|s| s.library_type_confirmed == Some(true))
        {
            "; RSeQC agrees with nf-core's guess"
        } else {
            ""
        };
        add(
            Kind::LibraryType,
            None,
            format!(
                "Library type: {}, the same in every sample{checked}.",
                library_label(code)
            ),
        );
    }
    if let Some(r) = range(samples.iter().filter_map(|s| s.percent_intergenic))
        .filter(|(_, hi)| *hi <= 20.)
        .filter(|_| samples.iter().all(|s| s.percent_intergenic.is_some()))
    {
        add(
            Kind::Intergenic,
            None,
            format!(
                "Between genes: {} of the reads, under one in five in every sample.",
                across(r, whole_percent)
            ),
        );
    }
    let max = types.values().copied().max().unwrap_or(0);
    let mut modes = types.iter().filter(|&(_, &n)| n == max);
    let usual = modes
        .next()
        .filter(|_| modes.next().is_none())
        .map(|(&c, _)| c);
    for row in &samples {
        let sample = Some(row.sample.as_str());
        if let Some(pct) = row.percent_aligned.filter(|pct| *pct < 50.) {
            let advice = if pct < 30. {
                " Is this the right organism?"
            } else {
                ""
            };
            add(
                Kind::Aligned,
                sample,
                format!(
                    "{}: only {} of the kept reads aligned to one place in the genome.{advice}",
                    row.sample,
                    percent(pct)
                ),
            );
        }
        if let Some((reads, median)) = row
            .reads
            .zip(median_reads)
            .filter(|(reads, median)| (*reads as f64) < median / 3.)
        {
            add(
                Kind::ReadDepth,
                sample,
                format!(
                    "{}: {} {}, under a third of the median ({}).",
                    row.sample,
                    read_number(reads as f64),
                    if row.paired { "read pairs" } else { "reads" },
                    read_number(median)
                ),
            );
        }
        if let Some(code) = row
            .library_type
            .as_deref()
            .filter(|code| types.len() > 1 && Some(*code) != usual)
        {
            add(
                Kind::LibraryType,
                sample,
                format!(
                    "{}: {}, a different library type from other samples.",
                    row.sample,
                    library_label(code)
                ),
            );
        } else if row.library_type_confirmed == Some(false) {
            add(
                Kind::LibraryType,
                sample,
                format!(
                    "{}: RSeQC doesn't agree with nf-core's guess of the library type.",
                    row.sample
                ),
            );
        }
        if let Some(rrna) = row.percent_ribosomal.filter(|pct| *pct > 20.) {
            add(
                Kind::Ribosomal,
                sample,
                format!(
                    "{}: {} of its reads are on ribosomal RNA genes, above 20%. The depletion or poly-A selection didn't work well for this sample.",
                    row.sample,
                    percent(rrna)
                ),
            );
        }
        if let Some(between) = row.percent_intergenic.filter(|pct| *pct > 20.) {
            add(
                Kind::Intergenic,
                sample,
                format!(
                    "{}: {} of its reads land between genes, more than one in five. It can be a sign of DNA in the RNA.",
                    row.sample,
                    percent(between)
                ),
            );
        }
    }
    let warning_count = checks
        .iter()
        .filter(|check| check.outcome == GuidedOutcome::Warning)
        .count();
    ReadsQuality {
        route: ReadsRoute::Pipeline,
        summary,
        median_reads,
        median_percent_counted: median(aligned()),
        warning_count,
        checks,
        table: TABLE.into(),
        figures: Vec::new(),
        figure_notes: Vec::new(),
        multiqc_report: report,
        samples,
    }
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
    let markers = annotation.and_then(|path| Markers::read(path).ok());
    let rows = work
        .samples
        .iter()
        .filter(|sample| counted.contains(&sample.name))
        .map(|sample| sample_quality(project, &sample.name, sample.paired, markers.as_ref()))
        .collect();
    let report = project
        .join(PIPELINE_MULTIQC)
        .is_file()
        .then(|| PIPELINE_MULTIQC.to_owned());
    let mut quality = make_quality(rows, report);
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
    let status = std::process::Command::new(rscript)
        .args(["--vanilla", "-e", PLOTS, TABLE, COVERAGE])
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
    quality.multiqc_report = quality
        .multiqc_report
        .filter(|file| project.join(file).is_file());
    Some(quality)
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
    let pin = &*super::PIN;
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
    text.push_str(" Please cite nf-core/rnaseq (doi:10.5281/zenodo.1400710), the nf-core framework (Ewels et al., Nat Biotechnol 2020) and the tools in the pipeline's CITATIONS.md.");
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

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
                "Uniquely aligned: 84% to 93%, above 70% in every sample.",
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
            "Uniquely aligned: 61%, above 50% in every sample."
        );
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
