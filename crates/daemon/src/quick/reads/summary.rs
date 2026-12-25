//! Read quality from the tools' own measurements. The shares of ribosomal and
//! mitochondrial RNA use Salmon's unrounded fragments, before length scaling.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::Command;

use anyhow::{Result, ensure};
use flate2::read::MultiGzDecoder;
use sandhill_proto::{
    GuidedAnalysis, GuidedCheck, GuidedFigure, GuidedOutcome, GuidedStatus, GuidedStep,
    GuidedStepId, ReadsQuality, ReadsQualityCheck, ReadsQualityCheckKind as Kind,
    ReadsQualitySample, ReadsRoute,
};
use serde::Deserialize;

use super::{Sample, run};

pub(super) const MULTIQC: &str = "results/reads/multiqc_report.html";
pub(super) const TABLE: &str = "results/reads/read_quality.tsv";
const FIGURES: &[(&str, &str)] = &[
    ("read-pairs-per-sample", "Read pairs per sample"),
    ("ribosomal-rna", "Reads on ribosomal RNA genes"),
];
const PLOTS: &str = include_str!("../../../assets/quick/read-quality.R");

/// Whether `code` fits in Rscript's `-e`: R drops a longer one, with only a
/// warning, and draws nothing. R counts it as its front end writes it, each
/// space as `~+~` and each new line as `~n~`, and stops at 10,000 bytes.
#[cfg(test)]
pub(crate) fn fits_rscript_e(code: &str) -> bool {
    code.replace(' ', "~+~").replace('\n', "~n~").len() + 2 <= 10_000
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub(super) struct Salmon {
    pub num_processed: Option<u64>,
    pub num_mapped: Option<u64>,
    pub percent_mapped: Option<f64>,
    detected_library_type: Option<String>,
    library_types: Vec<String>,
    meta_info_complete: bool,
    diagnostics: Vec<Diagnostic>,
}

#[derive(Deserialize)]
struct Diagnostic {
    code: String,
}

impl Salmon {
    pub(super) fn no_fragments_mapped(&self, input_fragments: u64) -> bool {
        self.meta_info_complete
            && self.num_processed == Some(input_fragments)
            && self.num_mapped == Some(0)
            && self
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "no_fragments_mapped")
    }
    pub(super) fn library_type(&self) -> Option<String> {
        self.detected_library_type
            .as_ref()
            .or(self.library_types.first())
            .filter(|label| !label.is_empty() && label.as_str() != "A")
            .cloned()
    }
}

pub(super) fn salmon_info(path: &Path) -> Salmon {
    fs::read(path.join("aux_info/meta_info.json"))
        .ok()
        .and_then(|raw| serde_json::from_slice(&raw).ok())
        .unwrap_or_default()
}

pub(super) fn library_label(code: &str) -> &str {
    match code {
        "IU" => "paired-end, unstranded",
        "ISR" => "paired-end, stranded (reverse)",
        "ISF" => "paired-end, stranded (forward)",
        "OU" => "paired-end, outward, unstranded",
        "OSR" => "paired-end, outward, stranded (reverse)",
        "OSF" => "paired-end, outward, stranded (forward)",
        "MU" => "paired-end, same direction, unstranded",
        "MSR" => "paired-end, same direction, stranded (reverse)",
        "MSF" => "paired-end, same direction, stranded (forward)",
        "U" => "single-end, unstranded",
        "SR" => "single-end, stranded (reverse)",
        "SF" => "single-end, stranded (forward)",
        _ => code,
    }
}

#[derive(Deserialize)]
struct Fastp {
    summary: Filters,
    duplication: Option<Duplication>,
}

#[derive(Deserialize)]
struct Filters {
    before_filtering: Filter,
    after_filtering: Filter,
}

#[derive(Deserialize)]
struct Filter {
    total_reads: u64,
}

#[derive(Deserialize)]
struct Duplication {
    rate: f64,
}

fn sample_quality(
    project: &Path,
    sample: &Sample,
    annotation: Option<&Markers>,
) -> ReadsQualitySample {
    let path = run::destination(project, &sample.name);
    let salmon = salmon_info(&path.join("salmon"));
    let paired = sample.lanes[0].len() == 2;
    let mates = if paired { 2 } else { 1 };
    let mut measured = 0;
    let (mut reads, mut kept, mut duplicate_reads, mut duplicate_weight) = (0, 0, 0., 0);
    for lane in 1..=sample.lanes.len() {
        let file = path.join(format!("{}-L{lane}.fastp.json", sample.name));
        if let Some(report) = fs::read(file)
            .ok()
            .and_then(|raw| serde_json::from_slice::<Fastp>(&raw).ok())
        {
            let before = report.summary.before_filtering.total_reads / mates;
            reads += before;
            kept += report.summary.after_filtering.total_reads / mates;
            measured += 1;
            if let Some(duplication) = report.duplication.filter(|d| (0. ..=1.).contains(&d.rate)) {
                duplicate_reads += before as f64 * duplication.rate;
                duplicate_weight += before;
            }
        }
    }
    let all_lanes = measured == sample.lanes.len();
    let (percent_ribosomal, percent_mitochondrial) = annotation
        .and_then(|markers| markers.shares(&path.join("salmon/quant.sf")).ok())
        .unwrap_or_default();
    let library_type = salmon.library_type();
    ReadsQualitySample {
        sample: sample.name.clone(),
        paired,
        reads: all_lanes.then_some(reads),
        kept: if all_lanes {
            Some(kept)
        } else {
            salmon.num_processed
        },
        counted: salmon.num_mapped,
        percent_kept: (all_lanes && reads > 0).then_some(100. * kept as f64 / reads as f64),
        percent_counted: salmon.percent_mapped.filter(|n| (0. ..=100.).contains(n)),
        library_type_label: library_type
            .as_deref()
            .map(library_label)
            .map(str::to_owned),
        library_type,
        percent_duplicated: (all_lanes && duplicate_weight > 0 && duplicate_weight == reads)
            .then_some(100. * duplicate_reads / duplicate_weight as f64),
        percent_ribosomal,
        percent_mitochondrial,
        ..ReadsQualitySample::default()
    }
}

pub(super) struct Markers(HashMap<String, (bool, bool)>);

fn attr<'a>(attributes: &'a str, name: &str) -> Option<&'a str> {
    attributes.split(';').find_map(|attr| {
        let (key, value) = attr.trim().split_once(' ')?;
        (key == name).then(|| value.trim().trim_matches('"'))
    })
}

impl Markers {
    pub(super) fn read(path: &Path) -> Result<Self> {
        let file = File::open(path)?;
        let mut raw: Box<dyn Read> = if path.extension().is_some_and(|ext| ext == "gz") {
            Box::new(MultiGzDecoder::new(file))
        } else {
            Box::new(file)
        };
        let mut input = BufReader::new(&mut raw);
        let mut line = String::new();
        let mut markers = HashMap::new();
        let mut transcripts = 0;
        while input.read_line(&mut line)? != 0 {
            let mut fields = line.trim_end().splitn(9, '\t');
            let chromosome = fields.next().unwrap_or_default();
            if fields.nth(1) == Some("transcript")
                && let Some(attributes) = fields.nth(5)
            {
                transcripts += 1;
                let mitochondrial = matches!(chromosome, "chrM" | "MT" | "M" | "chrMT");
                let ribosomal = matches!(
                    attr(attributes, "gene_type").or_else(|| attr(attributes, "gene_biotype")),
                    Some("rRNA" | "Mt_rRNA")
                );
                if (mitochondrial || ribosomal)
                    && let Some(id) = attr(attributes, "transcript_id")
                {
                    markers.insert(id.to_owned(), (ribosomal, mitochondrial));
                }
            }
            line.clear();
        }
        ensure!(
            transcripts > 0,
            "The reference has no transcript annotation."
        );
        Ok(Markers(markers))
    }

    pub(super) fn shares(&self, quant: &Path) -> Result<(Option<f64>, Option<f64>)> {
        let mut lines = BufReader::new(File::open(quant)?).lines();
        let header = lines.next().transpose()?.unwrap_or_default();
        ensure!(
            header == "Name\tLength\tEffectiveLength\tTPM\tNumReads",
            "The Salmon table is missing its read estimates."
        );
        let (mut total, mut rrna, mut mito) = (0., 0., 0.);
        for row in lines {
            let row = row?;
            let (id, rest) = row
                .split_once('\t')
                .ok_or_else(|| anyhow::anyhow!("The Salmon table has an incomplete row."))?;
            let fragments: f64 = rest
                .rsplit_once('\t')
                .map(|(_, count)| count)
                .unwrap_or("")
                .parse()?;
            ensure!(
                fragments.is_finite() && fragments >= 0.,
                "The Salmon table has an invalid estimate."
            );
            total += fragments;
            if let Some(&(r, m)) = self.0.get(id.split('|').next().unwrap_or(id)) {
                if r {
                    rrna += fragments;
                }
                if m {
                    mito += fragments;
                }
            }
        }
        if total == 0. {
            Ok((None, None))
        } else {
            Ok((Some(100. * rrna / total), Some(100. * mito / total)))
        }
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

fn across((lo, hi): (f64, f64), display: impl Fn(f64) -> String) -> String {
    let left = display(lo);
    let right = display(hi);
    if left == right {
        left
    } else {
        format!("{left} to {right}")
    }
}

fn percent(n: f64) -> String {
    format!("{n:.1}%")
}

fn types(rows: &[ReadsQualitySample]) -> BTreeMap<&str, usize> {
    let mut types = BTreeMap::new();
    for row in rows {
        if let Some(library) = row.library_type.as_deref() {
            *types.entry(library).or_default() += 1;
        }
    }
    types
}

/// What a quality review measures and how it says it: the quick count's
/// share counted (`QUICK`), or the full pipeline's share uniquely aligned
/// (`pipeline::quality`'s). The checks, their cutoffs and their order are
/// the same.
pub(super) struct Measure {
    pub(super) route: ReadsRoute,
    pub(super) kind: Kind,
    /// One sample's measure, in percent.
    pub(super) of: fn(&ReadsQualitySample) -> Option<f64>,
    /// How a range of it reads: "84.1%" or "84%".
    pub(super) shown: fn(f64) -> String,
    /// After the range in the summary: "counted".
    pub(super) summary: &'static str,
    /// The check when every sample is at 50% or more, as in "Share
    /// counted: 84.1% to 93.0%, at least 70% in every sample.".
    pub(super) pass: (&'static str, &'static str),
    /// A sample under 50%, after "only 41.0%".
    pub(super) low: &'static str,
    /// Over 20% on ribosomal RNA genes: whose reads, then what it means.
    pub(super) ribosomal: (&'static str, &'static str),
    /// RSeQC's word on the library type, and the reads between genes.
    pub(super) pipeline: bool,
    pub(super) table: &'static str,
}

const QUICK: Measure = Measure {
    route: ReadsRoute::Quick,
    kind: Kind::Counted,
    of: |s| s.percent_counted,
    shown: percent,
    summary: "counted",
    pass: ("Share counted", "at least"),
    low: "of the trimmed reads were counted",
    ribosomal: (
        "its counted reads",
        "The depletion or poly-A selection may not have worked well.",
    ),
    pipeline: false,
    table: TABLE,
};

/// The quick count's review of a folder of one experiment.
#[cfg(test)]
fn make_quality(samples: Vec<ReadsQualitySample>, multiqc_report: Option<String>) -> ReadsQuality {
    review_within(samples, multiqc_report, &QUICK, &HashMap::new())
}

/// The quick count's review with each sample's experiment.
#[cfg(test)]
pub(crate) fn make_quality_for_tests(
    samples: Vec<ReadsQualitySample>,
    experiments: &HashMap<String, String>,
) -> ReadsQuality {
    review_within(samples, None, &QUICK, experiments)
}

/// One experiment's samples in a review: their median reads and their
/// library types.
struct Within<'a> {
    median_reads: Option<f64>,
    libraries: BTreeMap<&'a str, usize>,
    usual: Option<&'a str>,
}

/// The summary sentence and the checks of a quality review, its reads and
/// library types compared within each sample's experiment (`docs/design/experiment-groups-plan.md`,
/// section 3.2), so an experiment sequenced shallower on purpose, or made
/// with another kit, isn't flagged. `experiments` holds each sample's
/// experiment, `""` for none; with one experiment it is today's review.
pub(super) fn review_within(
    samples: Vec<ReadsQualitySample>,
    multiqc_report: Option<String>,
    m: &Measure,
    experiments: &HashMap<String, String>,
) -> ReadsQuality {
    let read_depth = || samples.iter().filter_map(|s| s.reads.map(|n| n as f64));
    let measure = || samples.iter().filter_map(m.of);
    let median_reads = median(read_depth());
    let measured = range(measure()).filter(|_| measure().count() == samples.len());
    let libraries = types(&samples);
    let common = libraries
        .keys()
        .next()
        .filter(|_| libraries.len() == 1)
        .copied();
    let of = |row: &ReadsQualitySample| -> String {
        experiments.get(&row.sample).cloned().unwrap_or_default()
    };
    let mut members = BTreeMap::<String, Vec<ReadsQualitySample>>::new();
    for row in &samples {
        members.entry(of(row)).or_default().push(row.clone());
    }
    let several = members.len() > 1;
    let named = members.keys().filter(|name| !name.is_empty()).count();
    let within: HashMap<&str, Within<'_>> = members
        .iter()
        .map(|(name, rows)| {
            let libraries = types(rows);
            let max = libraries.values().copied().max().unwrap_or(0);
            let mut modes = libraries.iter().filter(|&(_, &n)| n == max);
            let usual = modes
                .next()
                .filter(|_| modes.next().is_none())
                .map(|(&code, _)| code);
            let group = Within {
                median_reads: median(rows.iter().filter_map(|s| s.reads.map(|n| n as f64))),
                libraries,
                usual,
            };
            (name.as_str(), group)
        })
        .collect();
    let group = |row: &ReadsQualitySample| &within[of(row).as_str()];
    let mut parts = vec![format!(
        "{} {}{}",
        samples.len(),
        if samples.len() == 1 {
            "sample"
        } else {
            "samples"
        },
        if several && named > 1 {
            format!(" in {named} experiments")
        } else {
            String::new()
        }
    )];
    if let Some(reads) = range(read_depth()).filter(|_| read_depth().count() == samples.len()) {
        let unit = if samples.iter().all(|s| s.paired) {
            "read pairs"
        } else {
            "reads or read pairs"
        };
        parts.push(format!("{} {unit} per sample", across(reads, read_number)));
    }
    if let Some(r) = measured {
        parts.push(format!("{} {}", across(r, m.shown), m.summary));
    }
    if let Some(library) = common.filter(|_| samples.iter().all(|s| s.library_type.is_some())) {
        parts.push(format!("all {}", library_label(library)));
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
    if let Some(r) = measured.filter(|(lo, _)| *lo >= 50.) {
        let line = if r.0 >= 70. { 70 } else { 50 };
        let (label, over) = m.pass;
        add(
            m.kind,
            None,
            format!(
                "{label}: {}, {over} {line}% in every sample.",
                across(r, m.shown)
            ),
        );
    }
    let deep_enough = |row: &ReadsQualitySample| {
        row.reads
            .zip(group(row).median_reads)
            .is_some_and(|(reads, median)| reads as f64 >= median / 3.)
    };
    if several {
        if read_depth().count() == samples.len() && samples.iter().all(deep_enough) {
            add(
                Kind::ReadDepth,
                None,
                "Reads per sample: none under a third of its experiment’s median.".into(),
            );
        }
    } else if let Some(median) = median_reads.filter(|median| {
        read_depth().count() == samples.len() && read_depth().all(|n| n >= median / 3.)
    }) {
        add(
            Kind::ReadDepth,
            None,
            format!(
                "Reads per sample: none under a third of the median ({}).",
                read_number(median)
            ),
        );
    }
    let each_alike = several
        && common.is_none()
        && samples.iter().all(|s| s.library_type.is_some())
        && within.values().all(|group| group.libraries.len() == 1);
    if each_alike {
        add(
            Kind::LibraryType,
            None,
            "Library type: the same within each experiment.".into(),
        );
    }
    if let Some(code) = common.filter(|_| samples.iter().all(|s| s.library_type.is_some())) {
        let checked = if m.pipeline
            && samples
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
        .filter(|(_, hi)| m.pipeline && *hi <= 20.)
        .filter(|_| samples.iter().all(|s| s.percent_intergenic.is_some()))
    {
        add(
            Kind::Intergenic,
            None,
            format!(
                "Between genes: {} of the reads, under one in five in every sample.",
                across(r, m.shown)
            ),
        );
    }
    for row in &samples {
        let sample = Some(row.sample.as_str());
        if let Some(pct) = (m.of)(row).filter(|pct| *pct < 50.) {
            let advice = if pct < 30. {
                " Is this the right organism?"
            } else {
                ""
            };
            add(
                m.kind,
                sample,
                format!("{}: only {} {}.{advice}", row.sample, percent(pct), m.low),
            );
        }
        let own = group(row);
        if let Some((reads, median)) = row
            .reads
            .zip(own.median_reads)
            .filter(|(reads, median)| (*reads as f64) < median / 3.)
        {
            add(
                Kind::ReadDepth,
                sample,
                format!(
                    "{}: {} {}, under a third of {} ({}).",
                    row.sample,
                    read_number(reads as f64),
                    if row.paired { "read pairs" } else { "reads" },
                    if several {
                        "its experiment’s median"
                    } else {
                        "the median"
                    },
                    read_number(median)
                ),
            );
        }
        if let Some(code) = row
            .library_type
            .as_deref()
            .filter(|code| own.libraries.len() > 1 && Some(*code) != own.usual)
        {
            add(
                Kind::LibraryType,
                sample,
                format!(
                    "{}: {}, a different library type from {}.",
                    row.sample,
                    library_label(code),
                    if several {
                        "the other samples of its experiment"
                    } else {
                        "other samples"
                    }
                ),
            );
        } else if m.pipeline && row.library_type_confirmed == Some(false) {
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
            let (whose, meaning) = m.ribosomal;
            add(
                Kind::Ribosomal,
                sample,
                format!(
                    "{}: {} of {whose} are on ribosomal RNA genes, above 20%. {meaning}",
                    row.sample,
                    percent(rrna)
                ),
            );
        }
        if let Some(between) = row
            .percent_intergenic
            .filter(|pct| m.pipeline && *pct > 20.)
        {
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
        route: m.route,
        median_percent_counted: median(measure()),
        samples,
        summary,
        median_reads,
        checks,
        warning_count,
        table: m.table.into(),
        figures: Vec::new(),
        figure_notes: Vec::new(),
        multiqc_report,
    }
}

pub(super) fn saved(analysis: &GuidedAnalysis) -> Option<ReadsQuality> {
    let step = analysis
        .steps
        .iter()
        .find(|step| step.id == GuidedStepId::ReadQuality)?;
    serde_json::from_value(step.facts.clone()).ok()
}

pub(super) fn measure(
    project: &Path,
    samples: &[Sample],
    annotation: Option<&Path>,
    rscript: Option<&Path>,
) -> Result<ReadsQuality> {
    let markers = annotation.and_then(|file| match Markers::read(file) {
        Ok(markers) => Some(markers),
        Err(error) => {
            eprintln!("Could not read the gene types for Read quality: {error:#}");
            None
        }
    });
    let rows = samples
        .iter()
        .filter(|sample| run::complete(project, &sample.name))
        .map(|sample| sample_quality(project, sample, markers.as_ref()))
        .collect();
    let report = project.join(MULTIQC).is_file().then(|| MULTIQC.to_owned());
    let experiments = super::experiments::of_project(project);
    let mut quality = review_within(rows, report, &QUICK, &experiments);
    let card = crate::quick::folder::card(project)?;
    let factor = card
        .factors
        .as_ref()
        .and_then(|factors| factors.value.first());
    let labels: HashMap<_, _> = factor
        .into_iter()
        .flat_map(|factor| &factor.assignments)
        .map(|(sample, group)| (sample.as_str(), group.as_str()))
        .collect();
    let mut table = String::from(
        "sample\tpaired\treads\tkept\tcounted\tpercent_kept\tpercent_counted\tlibrary_type\tpercent_duplicated\tpercent_ribosomal\tpercent_mitochondrial\tgroup\n",
    );
    fn cell(n: Option<impl ToString>) -> String {
        n.map(|n| n.to_string()).unwrap_or_default()
    }
    for row in &quality.samples {
        writeln!(
            table,
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            row.sample,
            row.paired,
            cell(row.reads),
            cell(row.kept),
            cell(row.counted),
            cell(row.percent_kept),
            cell(row.percent_counted),
            row.library_type.as_deref().unwrap_or(""),
            cell(row.percent_duplicated),
            cell(row.percent_ribosomal),
            cell(row.percent_mitochondrial),
            labels
                .get(row.sample.as_str())
                .unwrap_or(&"")
                .replace(['\r', '\n', '\t'], " "),
        )?;
    }
    crate::files::write_atomic(&project.join(TABLE), table.as_bytes())?;
    let made = if let Some(rscript) = rscript {
        figures(project, rscript, &quality)
    } else {
        Err(anyhow::anyhow!("Sandhill's counting R is unavailable."))
    };
    match made {
        Ok((figures, notes)) => {
            quality.figures = figures;
            quality.figure_notes = notes;
        }
        Err(error) => {
            for (_, label) in FIGURES {
                let note = format!("{label} skipped. {error}");
                eprintln!("{note}");
                quality.figure_notes.push(note);
            }
        }
    }
    Ok(quality)
}

fn figures(
    project: &Path,
    rscript: &Path,
    quality: &ReadsQuality,
) -> Result<(Vec<GuidedFigure>, Vec<String>)> {
    let out = project.join("results/figures");
    super::run::plain_dir(&out)?;
    let temp = tempfile::tempdir_in(&out)?;
    let plot_read_depth = quality
        .samples
        .iter()
        .any(|s| s.reads.zip(s.counted).is_some());
    let plot_rrna = quality
        .samples
        .iter()
        .any(|s| s.percent_ribosomal.is_some());
    let status = Command::new(rscript)
        .args(["--vanilla", "-e", PLOTS, TABLE])
        .arg(temp.path())
        .env_remove("R_HOME")
        .env_remove("R_LIBS")
        .env_remove("R_LIBS_USER")
        .env_remove("R_LIBS_SITE")
        .current_dir(project)
        .status()?;
    let mut figures = Vec::new();
    let mut notes = Vec::new();
    for ((stem, label), has_data) in FIGURES.iter().zip([plot_read_depth, plot_rrna]) {
        let name = format!("{stem}.png");
        let source = temp.path().join(&name);
        if source.is_file() {
            fs::rename(source, out.join(&name))?;
            figures.push(GuidedFigure {
                file: format!("results/figures/{name}"),
                label: (*label).into(),
                plot: None,
                table: None,
            });
        } else {
            let reason = if !has_data {
                "the needed measurements are missing."
            } else if !status.success() {
                "R stopped while drawing it."
            } else {
                "R couldn't draw it."
            };
            let note = format!("{label} skipped because {reason}");
            eprintln!("{note}");
            notes.push(note);
        }
    }
    Ok((figures, notes))
}

pub(super) fn record(analysis: &mut GuidedAnalysis, quality: &ReadsQuality) -> Result<()> {
    if let Some(step) = analysis
        .steps
        .iter_mut()
        .find(|step| step.id == GuidedStepId::ReadQuality)
    {
        record_step(step, quality)?;
    }
    Ok(())
}

/// Read quality's step from either way's measurements, its table and
/// figures among its outputs.
pub(super) fn record_step(step: &mut GuidedStep, quality: &ReadsQuality) -> Result<()> {
    step.status = if quality.warning_count == 0 {
        GuidedStatus::Done
    } else {
        GuidedStatus::Warning
    };
    step.sentence = Some(quality.summary.clone());
    step.checks = quality
        .checks
        .iter()
        .map(|check| GuidedCheck {
            outcome: check.outcome,
            text: check.text.clone(),
        })
        .collect();
    let table = if quality.table.is_empty() {
        TABLE.to_owned()
    } else {
        quality.table.clone()
    };
    step.figures.clear();
    step.outputs = [table]
        .into_iter()
        .chain(quality.multiqc_report.clone())
        .collect();
    step.set_figures(quality.figures.clone());
    step.facts = serde_json::to_value(quality)?;
    Ok(())
}

pub(in crate::quick) fn methods(analysis: &GuidedAnalysis, done: &[&GuidedStep]) -> Option<String> {
    if analysis.kind == sandhill_proto::GuidedKind::SingleCell {
        return super::cells::quality::methods(analysis, done);
    }
    if analysis.kind == sandhill_proto::GuidedKind::BulkAtacseq {
        return super::pipeline::atac_guide::methods(analysis, done);
    }
    if analysis.kind == sandhill_proto::GuidedKind::ChipCut {
        return super::pipeline::atac_guide::chip_methods(analysis, done);
    }
    if analysis.reads_counts() == Some(sandhill_proto::PIPELINE_COUNTS) {
        return super::pipeline::quality::methods(analysis, done);
    }
    quick_methods(analysis, done)
}

pub(in crate::quick) fn quick_methods(
    analysis: &GuidedAnalysis,
    done: &[&GuidedStep],
) -> Option<String> {
    if analysis.kind != sandhill_proto::GuidedKind::BulkRnaseq
        || analysis.reads_counts() != Some(sandhill_proto::READS_COUNTS)
    {
        return None;
    }
    let reads = analysis.reads.as_ref()?;
    let reference = reads.reference.as_ref()?;
    let quality = saved(analysis)?;
    let tool = |name: &str| {
        reads
            .tools
            .iter()
            .find(|tool| tool.name.eq_ignore_ascii_case(name))
            .map_or_else(
                || name.to_owned(),
                |tool| format!("{name} {}", tool.version),
            )
    };
    let index = match reference.index {
        sandhill_proto::ReadsIndex::Full => "the whole genome as decoy",
        sandhill_proto::ReadsIndex::Small => "the smaller index (transcripts only)",
        sandhill_proto::ReadsIndex::SingleCell => return None,
    };
    let name = reference.organism_name();
    let source = match &reference.origin {
        sandhill_proto::ReadsReferenceOrigin::Files { fingerprint, .. } => {
            format!("the user-supplied {name} reference (SHA-256 {fingerprint})")
        }
        sandhill_proto::ReadsReferenceOrigin::Ensembl { .. } => format!(
            "the {name} Ensembl {} transcripts ({})",
            reference.release, reference.genome
        ),
        _ => format!(
            "the {} {} transcripts ({})",
            reference.origin.provider(),
            reference.release,
            reference.genome
        ),
    };
    let mut text = format!(
        "Counting the reads. Reads were trimmed with {} and counted with {} against {source}, with {index}.",
        tool("fastp"),
        tool("Salmon"),
    );
    let libraries = types(&quality.samples);
    match libraries.keys().copied().collect::<Vec<_>>().as_slice() {
        [] => text.push_str(" Salmon corrected for sequence and GC bias."),
        [one] => {
            let _ = write!(
                text,
                " Salmon found the library type, {}, and corrected for sequence and GC bias.",
                library_label(one)
            );
        }
        many => {
            let labels = many
                .iter()
                .map(|code| library_label(code))
                .collect::<Vec<_>>();
            let _ = write!(
                text,
                " Salmon found several library types ({}). It corrected for sequence and GC bias.",
                labels.join("; ")
            );
        }
    }
    let _ = write!(
        text,
        " {} added the transcripts up to genes as length-scaled counts, rounded to whole numbers, so the counts are estimates.",
        tool("tximport"),
    );
    let n = quality.samples.len();
    let _ = write!(text, " {n} {}", if n == 1 { "sample" } else { "samples" });
    let layout = quality.samples.first().filter(|first| {
        quality
            .samples
            .iter()
            .all(|row| row.paired == first.paired && row.reads.is_some())
    });
    if let Some(first) = layout
        && let Some(bounds) = range(
            quality
                .samples
                .iter()
                .filter_map(|row| row.reads)
                .map(|n| n as f64),
        )
    {
        let depth = if bounds.0 >= 1_000_000. {
            format!("{} million", across(bounds, |n| format!("{:.1}", n / 1e6)))
        } else {
            across(bounds, read_number)
        };
        let _ = write!(
            text,
            ", {depth} {}{}",
            if first.paired { "read pairs" } else { "reads" },
            if n > 1 { " each" } else { "" },
        );
    } else if n > 0 {
        let depths = quality
            .samples
            .iter()
            .map(|row| {
                let depth = row.reads.map_or_else(
                    || "input depth unavailable".into(),
                    |reads| {
                        format!(
                            "{} {}",
                            read_number(reads as f64),
                            if row.paired { "read pairs" } else { "reads" }
                        )
                    },
                );
                format!("{} ({depth})", row.sample)
            })
            .collect::<Vec<_>>();
        let _ = write!(text, ", with these input depths: {}", depths.join(", "));
    }
    let mut excluded = BTreeMap::new();
    for left in done.iter().flat_map(|step| &step.left_out) {
        excluded.insert(left.sample.as_str(), left.reason.as_str());
    }
    let complete: BTreeSet<_> = quality
        .samples
        .iter()
        .map(|row| row.sample.as_str())
        .collect();
    for sample in &reads.selection.samples {
        if !complete.contains(sample.name.as_str()) {
            excluded.entry(&sample.name).or_insert(if sample.included {
                "counting did not finish"
            } else {
                "left out in Your reads"
            });
        }
    }
    if excluded.is_empty() {
        text.push_str("; none left out.");
    } else {
        let names = excluded
            .into_iter()
            .map(|(sample, reason)| format!("{sample} ({reason})"))
            .collect::<Vec<_>>();
        let _ = write!(text, ". Samples left out were {}.", names.join(", "));
    }
    if quality.multiqc_report.is_some() {
        let _ = write!(text, " {} gathered the measurements.", tool("MultiQC"));
    }
    if let Some(counted_in) = reads.counted_in.as_deref() {
        let _ = write!(
            text,
            " {} The steps are in {} and {}.",
            super::experiments::analyses::methods_sentence(counted_in),
            sandhill_proto::READS_SCRIPT,
            super::experiments::adding::SCRIPT
        );
        return Some(text);
    }
    let _ = write!(text, " The steps are in {}.", sandhill_proto::READS_SCRIPT);
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_read_quality_figures_fit_in_rscript_e() {
        // They run as `Rscript -e`; the full pipeline's outgrew it once and
        // drew nothing (2026-12-07).
        assert!(fits_rscript_e(PLOTS));
        assert!(!fits_rscript_e(&"x <- 1\n".repeat(2000)));
    }

    #[test]
    fn the_read_quality_cutoffs_are_strict_and_duplication_is_informational() {
        let row = |sample: &str, reads, counted, rrna, code: &str| ReadsQualitySample {
            sample: sample.into(),
            paired: true,
            reads: Some(reads),
            kept: Some(reads),
            counted: None,
            percent_kept: Some(100.),
            percent_counted: Some(counted),
            library_type: Some(code.into()),
            library_type_label: Some(library_label(code).into()),
            percent_duplicated: Some(99.),
            percent_ribosomal: Some(rrna),
            percent_mitochondrial: Some(90.),
            ..ReadsQualitySample::default()
        };
        let report = make_quality(
            vec![
                row("one", 120, 80., 5., "ISR"),
                row("two", 120, 75., 1., "ISR"),
                row("boundary", 40, 50., 20., "ISR"),
                row("check", 30, 29., 20.1, "IU"),
                row("short", 120, 49.9, 1., "ISR"),
            ],
            None,
        );
        assert_eq!(report.median_reads, Some(120.));
        assert_eq!(report.median_percent_counted, Some(50.));
        assert_eq!(report.warning_count, 5);
        let concerns: Vec<_> = report
            .checks
            .iter()
            .filter(|check| check.outcome == GuidedOutcome::Warning)
            .collect();
        assert!(
            concerns
                .iter()
                .all(|check| matches!(check.sample.as_deref(), Some("check" | "short")))
        );
        assert!(
            concerns
                .iter()
                .any(|check| check.text.contains("right organism"))
        );
        assert!(concerns.iter().any(|check| check.kind == Kind::LibraryType));
    }

    #[test]
    fn rrna_and_mitochondrial_shares_use_unrounded_salmon_counts() {
        let dir = crate::quick::test_common::tempdir().unwrap();
        let annotation = dir.path().join("annotation.gtf");
        fs::write(&annotation, concat!(
            "chr1\ttest\ttranscript\t1\t2\t.\t+\t.\ttranscript_id \"rrna.1\"; gene_type \"rRNA\";\n",
            "chrM\ttest\ttranscript\t1\t2\t.\t+\t.\ttranscript_id \"mt.1\"; gene_type \"protein_coding\";\n",
            "chrM\ttest\ttranscript\t1\t2\t.\t+\t.\ttranscript_id \"mt-rrna.1\"; gene_type \"Mt_rRNA\";\n",
            "chr1\ttest\ttranscript\t1\t2\t.\t+\t.\ttranscript_id \"other.1\"; gene_type \"rRNA_pseudogene\";\n",
        )).unwrap();
        let quant = dir.path().join("quant.sf");
        fs::write(
            &quant,
            concat!(
                "Name\tLength\tEffectiveLength\tTPM\tNumReads\n",
                "rrna.1|gene\t100\t100\t999\t0.25\n",
                "mt.1\t100\t100\t1\t1\n",
                "mt-rrna.1\t100\t100\t0\t0.5\n",
                "other.1\t100\t100\t0\t2.25\n",
            ),
        )
        .unwrap();
        let (r, m) = Markers::read(&annotation).unwrap().shares(&quant).unwrap();
        assert_eq!((r, m), (Some(18.75), Some(37.5)));
    }

    /// Samples that reach every check of both quality reviews: each
    /// measure under, at and over its cutoffs, depths around a third of the
    /// median, one or two library types, RSeQC agreeing or not, reads
    /// between genes, and missing numbers.
    fn every_kind_of_sample() -> Vec<(&'static str, Vec<ReadsQualitySample>)> {
        #[allow(clippy::too_many_arguments)]
        fn row(
            sample: &str,
            paired: bool,
            reads: Option<u64>,
            share: Option<f64>,
            code: Option<&str>,
            confirmed: Option<bool>,
            rrna: Option<f64>,
            between: Option<f64>,
        ) -> ReadsQualitySample {
            ReadsQualitySample {
                sample: sample.into(),
                paired,
                reads,
                kept: reads,
                percent_kept: Some(97.5),
                percent_counted: share,
                percent_aligned: share,
                library_type: code.map(Into::into),
                library_type_label: code.map(|c| library_label(c).into()),
                library_type_confirmed: confirmed,
                percent_ribosomal: rrna,
                percent_intergenic: between,
                ..ReadsQualitySample::default()
            }
        }
        let fine = |name: &str, reads: u64, share: f64| {
            row(
                name,
                true,
                Some(reads),
                Some(share),
                Some("ISR"),
                Some(true),
                Some(3.),
                Some(4.),
            )
        };
        vec![
            ("none", Vec::new()),
            ("one sample", vec![fine("A1", 21_400_000, 85.25)]),
            (
                "every warning",
                vec![
                    row(
                        "ctrl_1",
                        true,
                        Some(30_000_000),
                        Some(90.),
                        Some("ISR"),
                        Some(true),
                        Some(3.),
                        Some(5.),
                    ),
                    row(
                        "ctrl_2",
                        false,
                        Some(25_000_000),
                        Some(72.),
                        Some("ISR"),
                        Some(true),
                        Some(4.),
                        Some(8.),
                    ),
                    row(
                        "trt_1",
                        true,
                        Some(6_000_000),
                        Some(45.),
                        Some("ISR"),
                        Some(false),
                        Some(25.),
                        Some(22.),
                    ),
                    row(
                        "trt_2",
                        true,
                        Some(28_000_000),
                        Some(25.),
                        Some("SR"),
                        Some(true),
                        Some(2.),
                        Some(3.),
                    ),
                    row(
                        "trt_3",
                        true,
                        Some(27_000_000),
                        Some(88.),
                        Some("ISR"),
                        None,
                        None,
                        None,
                    ),
                    row(
                        "trt_4",
                        true,
                        Some(500_000),
                        Some(60.),
                        None,
                        None,
                        Some(1.),
                        Some(2.),
                    ),
                ],
            ),
            (
                "at the cutoffs",
                vec![
                    row(
                        "a",
                        true,
                        Some(9_000_000),
                        Some(50.),
                        Some("IU"),
                        Some(true),
                        Some(20.),
                        Some(20.),
                    ),
                    row(
                        "b",
                        true,
                        Some(27_000_000),
                        Some(70.),
                        Some("IU"),
                        Some(true),
                        Some(20.1),
                        Some(20.1),
                    ),
                    row(
                        "c",
                        true,
                        Some(3_000_000),
                        Some(30.),
                        Some("IU"),
                        Some(true),
                        Some(0.),
                        Some(0.),
                    ),
                    row(
                        "d",
                        true,
                        Some(8_999_999),
                        Some(49.99),
                        Some("IU"),
                        Some(true),
                        Some(1.),
                        Some(1.),
                    ),
                ],
            ),
            (
                "all pass",
                vec![
                    fine("s1", 10_000_000, 55.),
                    fine("s2", 11_000_000, 80.),
                    fine("s3", 12_500_000, 91.4),
                ],
            ),
            (
                "all over seventy",
                vec![
                    fine("s1", 999_999, 70.),
                    fine("s2", 1_000_000, 70.04),
                    fine("s3", 1_000_001, 99.96),
                ],
            ),
            (
                "two library types, tied",
                vec![
                    fine("s1", 10_000_000, 80.),
                    row(
                        "s2",
                        true,
                        Some(10_000_000),
                        Some(80.),
                        Some("SF"),
                        Some(true),
                        Some(3.),
                        Some(4.),
                    ),
                ],
            ),
            (
                "numbers missing",
                vec![
                    row("m1", true, None, Some(80.), Some("ISR"), None, None, None),
                    row(
                        "m2",
                        false,
                        Some(5_000),
                        None,
                        Some("ISR"),
                        None,
                        None,
                        None,
                    ),
                    row("m3", true, Some(6_000), Some(81.), None, None, None, None),
                ],
            ),
        ]
    }

    /// Both quality reviews, as they read before they shared their checks
    /// (`docs/design/less-code-plan.md`, phase 3): every summary, check,
    /// wording and order, kept in `tests/fixtures/reads-quality.json`.
    #[test]
    fn both_quality_reviews_read_as_recorded() {
        let recorded: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../../tests/fixtures/reads-quality.json"
        ))
        .unwrap();
        let mut made = serde_json::Map::new();
        for (case, samples) in every_kind_of_sample() {
            let quick = make_quality(samples.clone(), Some("multiqc.html".into()));
            let full = crate::quick::reads::pipeline::quality::make_quality(samples, None);
            made.insert(
                case.into(),
                serde_json::json!({"quick": quick, "pipeline": full}),
            );
        }
        let made = serde_json::Value::Object(made);
        for (case, want) in recorded.as_object().unwrap() {
            assert_eq!(&made[case], want, "{case}");
        }
        assert_eq!(made, recorded);
    }
}
