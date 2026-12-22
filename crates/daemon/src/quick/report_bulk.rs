//! The Bulk RNA-seq and ATAC-seq Guides' report, slides and scripts, made
//! from what the steps saved (Juanjose, 2026-12-06,
//! `docs/design/report-slides-plan.md`): the slides place the pictures the
//! steps saved, results first and quality at the end, then one methods
//! slide per step and the references; each figure has a script that draws
//! it again by name through `scripts/sandhill-figures.R`.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use sandhill_proto::{
    FigureOption, GuidedAnalysis, GuidedFigure, GuidedKind, GuidedLanguage, GuidedStep,
    GuidedStepId, QuickDots, QuickFigure, QuickPlot, QuickRequest, QuickSettings,
};
use serde_json::Value;

use super::guided;

/// The drawing functions the figure scripts call.
const FIGURES_R: &str = include_str!("../../assets/quick/sandhill-figures.R");
/// ATAC-seq Read quality's drawing functions, copied beside the scripts.
pub(crate) const READ_QUALITY_R: &str = include_str!("../../assets/quick/atac-read-quality.R");
const READ_QUALITY: &str = "atac-read-quality.R";
/// Where Read quality keeps the measurements its figures are drawn from.
pub(crate) const READ_QUALITY_TABLES: &str = "results/peaks/read_quality_figures";

/// Beside the report: the scripts' folder, the methods to paste, and where
/// the figure scripts draw.
pub(crate) const SCRIPTS: &str = "scripts";
pub(crate) const METHODS: &str = sandhill_proto::REPORT_METHODS;
pub(crate) const REDRAWN: &str = "results/redrawn";
/// Where the whole-analysis script writes, never into `results/`.
pub(crate) const AGAIN: &str = "results-again";
const WHOLE: &str = "00-whole-analysis.R";

/// Steps whose figures are results, in the slides' first part.
const RESULTS: [GuidedStepId; 5] = [
    GuidedStepId::NearbyGenes,
    GuidedStepId::Changed,
    GuidedStepId::Motifs,
    GuidedStepId::Pathways,
    // RT-qPCR (western-qpcr-plan, section 15).
    GuidedStepId::CompareGroups,
];
/// Steps whose figures go under "Quality", at the end.
const QUALITY: [GuidedStepId; 4] = [
    GuidedStepId::ReadQuality,
    GuidedStepId::Quality,
    GuidedStepId::ReferenceGenes,
    // A Western blot's loading control (section 6).
    GuidedStepId::Normalise,
];

/// The Guides this report is for: Bulk RNA-seq and ATAC-seq, in R,
/// RT-qPCR and Western blot (`docs/design/western-qpcr-plan.md`,
/// sections 9 and 15).
pub(crate) fn applies(analysis: &GuidedAnalysis) -> bool {
    analysis.language == GuidedLanguage::R
        && matches!(
            analysis.kind,
            GuidedKind::BulkRnaseq
                | GuidedKind::BulkAtacseq
                | GuidedKind::ChipCut
                | GuidedKind::Rtqpcr
                | GuidedKind::WesternBlot
        )
}

/// The slides' file beside the report: `report-slides.qmd` for
/// `report.qmd`.
pub(crate) fn slides_file(report: &str) -> String {
    let stem = report.strip_suffix(".qmd").unwrap_or(report);
    format!("{stem}-slides.qmd")
}

/// One figure on its slide.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct DeckFigure {
    pub number: usize,
    pub step: GuidedStepId,
    pub file: String,
    pub label: String,
    pub comparison: Option<String>,
    /// The take-home, the slide's title.
    pub title: String,
    pub caption: String,
    /// `scripts/NN-….R`, when the figure has one.
    pub script: Option<String>,
    pub notes: &'static str,
    pub quality: bool,
}

/// Everything the slides show, numbered as they come.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Deck {
    pub title: String,
    pub subtitle: String,
    pub figures: Vec<DeckFigure>,
    /// The "Quality" section slide's number, when there are quality figures.
    pub quality_slide: Option<usize>,
    /// `(title, paragraph)`, one slide each.
    pub methods: Vec<(String, String)>,
    pub references: Vec<String>,
}

impl Deck {
    #[cfg(test)]
    /// Every slide's title in order, the title slide first: what the
    /// slides hold, for tests and the report.
    pub(crate) fn slide_titles(&self) -> Vec<String> {
        let mut titles = vec![self.title.clone()];
        for figure in &self.figures {
            if Some(figure.number - 1) == self.quality_slide {
                titles.push("Quality".into());
            }
            titles.push(figure.title.clone());
        }
        titles.extend(self.methods.iter().map(|(title, _)| title.clone()));
        for (at, _) in self.references.chunks(REFERENCES_PER_SLIDE).enumerate() {
            titles.push(if at == 0 {
                "References".into()
            } else {
                "References (continued)".into()
            });
        }
        titles
    }
}

const REFERENCES_PER_SLIDE: usize = 5;

/// What the deck is made from besides the record.
pub(crate) struct Extras<'a> {
    /// The two countings compared, when the report has their paragraph.
    pub compared: Option<&'a str>,
    pub compared_figure: Option<&'a GuidedFigure>,
    /// Whether a project file is there.
    pub exists: &'a dyn Fn(&str) -> bool,
}

/// The deck: results first, then the quality figures, the methods and the
/// references. A figure whose picture is gone is left out.
pub(crate) fn deck(analysis: &GuidedAnalysis, extras: &Extras<'_>) -> Deck {
    let done = guided::completed_steps(analysis);
    let comparisons = guided::comparison_of_tables(analysis);
    let order = analysis.step_order();
    let in_order = |ids: &[GuidedStepId]| -> Vec<&GuidedStep> {
        order
            .iter()
            .filter(|id| ids.contains(id))
            .filter_map(|id| done.iter().find(|step| step.id == *id).copied())
            .collect()
    };
    let mut figures = Vec::new();
    let mut number = 2;
    let mut add = |step: &GuidedStep, figure: &GuidedFigure, quality: bool, number: &mut usize| {
        if !safe_picture(&figure.file) || !(extras.exists)(&figure.file) {
            return;
        }
        let comparison = figure_comparison(step, figure, &comparisons);
        let script = has_script(step, figure).then(|| {
            format!(
                "{SCRIPTS}/{:02}-{}.R",
                *number,
                slug(&match &comparison {
                    Some(c) => format!("{} {c}", figure.label),
                    None => figure.label.clone(),
                })
            )
        });
        let title = take_home(analysis, step, figure, comparison.as_deref());
        let mut caption = figure.label.clone();
        if let Some(c) = &comparison {
            caption.push_str(&format!(" · {c}"));
        }
        if let Some(cutoffs) = cutoffs_words(analysis, step) {
            caption.push_str(&format!(" · {cutoffs}"));
        }
        if let Some(script) = &script {
            caption.push_str(&format!(" · {script}"));
        }
        figures.push(DeckFigure {
            number: *number,
            step: step.id,
            file: figure.file.clone(),
            label: figure.label.clone(),
            comparison,
            title,
            caption,
            script,
            notes: guided::explanation_for(analysis, step.id),
            quality,
        });
        *number += 1;
    };
    for step in in_order(&RESULTS) {
        for figure in &step.figures {
            add(step, figure, false, &mut number);
        }
    }
    let quality_slide = number;
    let before = number;
    number += 1;
    for step in in_order(&QUALITY) {
        for figure in &step.figures {
            add(step, figure, true, &mut number);
        }
        if step.id == GuidedStepId::ReadQuality
            && let Some(figure) = extras.compared_figure
        {
            add(step, figure, true, &mut number);
        }
    }
    let quality_slide = (number > before + 1).then_some(quality_slide);
    let methods = guided::titled_methods(analysis, &done, extras.compared);
    let paragraphs: Vec<String> = methods.iter().map(|(_, text)| text.clone()).collect();
    Deck {
        title: analysis.name.clone(),
        subtitle: subtitle(analysis),
        figures,
        quality_slide,
        methods,
        references: guided::references(analysis, &paragraphs),
    }
}

/// A picture the report and the slides may place: a PNG under `results/`
/// whose path is plain.
pub(crate) fn safe_picture(file: &str) -> bool {
    plain_results_file(file, "png")
}

/// A table the report may read: a CSV (or RT-qPCR's tab-separated
/// tables) under `results/` whose path is plain.
pub(crate) fn safe_table(file: &str) -> bool {
    plain_results_file(file, "csv") || plain_results_file(file, "tsv")
}

fn plain_results_file(file: &str, extension: &str) -> bool {
    let path = Path::new(file);
    path.starts_with("results")
        && path.extension().is_some_and(|ext| ext == extension)
        && path.components().all(|part| match part {
            std::path::Component::Normal(name) => name.to_str().is_some_and(|name| {
                !name.is_empty()
                    && name
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
            }),
            _ => false,
        })
}

/// The comparison a figure shows: its table's, or for Motifs, the one its
/// file is named after.
pub(crate) fn figure_comparison(
    step: &GuidedStep,
    figure: &GuidedFigure,
    comparisons: &HashMap<String, String>,
) -> Option<String> {
    if let Some(table) = &figure.table {
        return comparisons.get(table).cloned();
    }
    if step.id == GuidedStepId::Motifs {
        let named: Vec<&Value> = step.facts["comparisons"]
            .as_array()
            .into_iter()
            .flatten()
            .collect();
        if named.len() == 1 {
            return named[0]["comparison"].as_str().map(str::to_owned);
        }
        return comparisons
            .iter()
            .filter(|(table, _)| figure.file.contains(&format!("motifs_{table}")))
            .max_by_key(|(table, _)| table.len())
            .map(|(_, comparison)| comparison.clone());
    }
    None
}

/// Whether the figure has a script: a plot, or for Nearby genes and Motifs
/// the step itself, or Read quality's and the two countings' drawing files.
fn has_script(step: &GuidedStep, figure: &GuidedFigure) -> bool {
    figure_request(step, figure).is_some()
        || read_quality_figure(step.id, &figure.file).is_some()
        || (step.id == GuidedStepId::ReadQuality && file_figure(&figure.file).is_some())
}

/// A figure drawn by one of Sandhill's base-R files rather than by
/// `quick.R`: RNA-seq's Read quality (the counting's or the full
/// pipeline's) and the two countings compared.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct FileFigure {
    /// Its named function in `sandhill-figures.R`.
    pub function: &'static str,
    /// The tables the file draws from, as the function names them.
    pub tables: &'static [(&'static str, &'static str)],
    /// The drawing file, copied beside the scripts.
    pub file: &'static str,
    pub source: &'static str,
}

const QUICK_TABLE: &[(&str, &str)] = &[("table", "results/reads/read_quality.tsv")];
const PIPELINE_TABLES: &[(&str, &str)] = &[
    ("table", "results/pipeline/read_quality.tsv"),
    ("coverage", "results/pipeline/coverage_along_genes.tsv"),
];
const COMPARE_TABLES: &[(&str, &str)] = &[("genes", "results/compare/genes.tsv")];
const QUICK_R: &str = include_str!("../../assets/quick/read-quality.R");
const PIPELINE_R: &str = include_str!("../../assets/quick/pipeline-read-quality.R");
const COMPARE_R: &str = include_str!("../../assets/quick/compare-counts.R");

/// The base-R figure saved as `file`, if it is one.
pub(crate) fn file_figure(file: &str) -> Option<FileFigure> {
    let quick = |function| FileFigure {
        function,
        tables: QUICK_TABLE,
        file: "read-quality.R",
        source: QUICK_R,
    };
    let pipeline = |function| FileFigure {
        function,
        tables: PIPELINE_TABLES,
        file: "pipeline-read-quality.R",
        source: PIPELINE_R,
    };
    Some(match file {
        "results/figures/read-pairs-per-sample.png" => quick("read_pairs_plot"),
        "results/figures/ribosomal-rna.png" => quick("ribosomal_rna_plot"),
        "results/figures/pipeline-read-pairs-per-sample.png" => {
            pipeline("pipeline_read_pairs_plot")
        }
        "results/figures/pipeline-ribosomal-rna.png" => pipeline("pipeline_ribosomal_rna_plot"),
        "results/figures/pipeline-where-reads-fall.png" => pipeline("where_reads_fall_plot"),
        "results/figures/pipeline-coverage-along-genes.png" => {
            pipeline("coverage_along_genes_plot")
        }
        "results/compare/counts-both-ways.png" => FileFigure {
            function: "counts_both_ways_plot",
            tables: COMPARE_TABLES,
            file: "compare-counts.R",
            source: COMPARE_R,
        },
        _ => return None,
    })
}

/// A base-R figure's script: its named function called with the tables
/// its step saved.
fn file_figure_script(figure: &DeckFigure, script: &str, drawn: &FileFigure) -> String {
    let stem = Path::new(script)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("figure");
    let mut out = format!(
        "# Slide {}: {} (Read quality)\n# Draws the figure again from the measurements its step saved; nothing is\n# analysed again. Run it in R from the project folder:\n#   source({})\n\nsource(\"scripts/sandhill-figures.R\")\n\n{}(\n",
        figure.number,
        figure.label,
        r_string(script),
        drawn.function,
    );
    for (name, table) in drawn.tables {
        out.push_str(&format!("  {name} = {},\n", r_string(table)));
    }
    out.push_str(&format!(
        "  file = {}\n)\n",
        r_string(&format!("{REDRAWN}/{stem}.png"))
    ));
    out
}

/// ATAC-seq Read quality's figures, drawn from the measurements it saved
/// by the functions in `atac-read-quality.R`: the function and the table
/// it draws from, for the figure `figure`.
pub(crate) fn read_quality_figure(
    step: GuidedStepId,
    file: &str,
) -> Option<(&'static str, Option<&'static str>)> {
    if step != GuidedStepId::ReadQuality {
        return None;
    }
    let stem = file
        .strip_prefix("results/figures/read-quality-")?
        .strip_suffix(".png")?;
    Some(match stem {
        "fragment-sizes" => ("fragment_sizes_plot", Some("fragment_sizes.tsv")),
        "gene-starts" => ("gene_starts_plot", Some("gene_starts.tsv")),
        "usable-fragments" => ("usable_fragments_plot", None),
        "fragments-in-regions" => ("fragments_in_regions_plot", None),
        _ => return None,
    })
}

fn figure_request<'a>(step: &'a GuidedStep, figure: &GuidedFigure) -> Option<&'a QuickRequest> {
    step.requests.iter().find(|request| match request {
        QuickRequest::Plot { .. } => sandhill_proto::draws_figure(request, figure),
        QuickRequest::AtacNearby { .. } => step.id == GuidedStepId::NearbyGenes,
        QuickRequest::AtacMotifs { settings, .. } => {
            step.id == GuidedStepId::Motifs
                && Path::new(&figure.file)
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.ends_with(&format!("-{}.png", settings.output)))
        }
        _ => false,
    })
}

/// Motifs against the genome's figure, `<prefix>-genome-<output>.png`.
fn is_genome_figure(file: &str) -> bool {
    Path::new(file)
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.contains("-genome-"))
}

/// "R1881 vs Vehicle" → its higher and lower groups.
fn groups_of(comparison: &str) -> Option<(&str, &str)> {
    comparison.split_once(" vs ")
}

fn regions_or_genes(analysis: &GuidedAnalysis) -> &'static str {
    match analysis.kind {
        GuidedKind::ChipCut => "peaks",
        GuidedKind::BulkAtacseq => "regions",
        _ => "genes",
    }
}

/// The step's recorded entry for `comparison`, from `facts.comparisons`.
fn comparison_facts<'a>(
    step: &'a GuidedStep,
    comparison: Option<&str>,
    comparisons: &HashMap<String, String>,
) -> Option<&'a Value> {
    let entries = step.facts["comparisons"].as_array()?;
    if entries.len() == 1 {
        return entries.first();
    }
    let comparison = comparison?;
    entries.iter().find(|entry| {
        entry["comparison"].as_str() == Some(comparison)
            || entry["table"]
                .as_str()
                .and_then(|table| comparisons.get(table))
                .is_some_and(|c| c == comparison)
    })
}

/// The figure's one-line take-home in plain words, from the numbers its
/// step recorded; the figure's own name when there are none.
pub(crate) fn take_home(
    analysis: &GuidedAnalysis,
    step: &GuidedStep,
    figure: &GuidedFigure,
    comparison: Option<&str>,
) -> String {
    let comparisons = guided::comparison_of_tables(analysis);
    let atac = analysis.kind.peaks();
    let words = analysis.kind.region_words();
    let things = regions_or_genes(analysis);
    let count = |value: &Value, key: &str| value[key].as_u64();
    let label = figure.label.clone();
    let plot = figure.plot.map(|plot| {
        serde_json::to_value(plot)
            .ok()
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_default()
    });
    match step.id {
        // RT-qPCR: the step's own sentence, the first of it.
        GuidedStepId::CompareGroups if matches!(plot.as_deref(), Some("qpcr_by_group")) => step
            .sentence
            .as_deref()
            .and_then(|s| s.split_inclusive(". ").next())
            .map(|s| s.trim().trim_end_matches('.').to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or(label),
        GuidedStepId::CompareGroups if matches!(plot.as_deref(), Some("qpcr_fold_changes")) => {
            match step.facts["reference"].as_str() {
                Some(reference) => {
                    format!("Every fold change against {reference}, with its 95% interval")
                }
                None => label,
            }
        }
        GuidedStepId::ReferenceGenes => match step.sentence.as_deref() {
            Some(sentence) => format!("Reference genes: {sentence}"),
            None => label,
        },
        // The Signal's figures say what they show (genome-browser-plan,
        // section 6).
        GuidedStepId::Changed if matches!(plot.as_deref(), Some("signal_view")) => label,
        GuidedStepId::Changed if matches!(plot.as_deref(), Some("signal_top")) => {
            match comparison.and_then(groups_of) {
                Some((higher, lower)) => {
                    format!("{higher} against {lower}: the signal at the most changed regions")
                }
                None => label,
            }
        }
        GuidedStepId::Changed => {
            let Some(entry) = comparison_facts(step, comparison, &comparisons) else {
                return label;
            };
            let counts = &entry["counts"];
            let (Some(up), Some(down)) = (count(counts, "up"), count(counts, "down")) else {
                return label;
            };
            let (higher, lower) = comparison.and_then(groups_of).unwrap_or(("", ""));
            match plot.as_deref() {
                Some("ma") => match count(counts, "tested") {
                    Some(tested) => format!(
                        "{} of {tested} {things} did not change",
                        tested.saturating_sub(up + down)
                    ),
                    None => label,
                },
                Some("results_heatmap") => {
                    format!("The most changed {things}, sample by sample")
                }
                _ if words.chip && !higher.is_empty() => {
                    format!("{higher} gained {up} peaks and lost {down}")
                }
                _ if atac && !higher.is_empty() => {
                    format!("{higher} opened {up} regions and closed {down}")
                }
                _ if !higher.is_empty() => {
                    format!("{up} genes higher in {higher} and {down} lower than in {lower}")
                }
                _ => format!("{up} {things} up and {down} down"),
            }
        }
        GuidedStepId::Pathways => {
            let Some(entry) = comparison_facts(step, comparison, &comparisons) else {
                return label;
            };
            let counts = &entry["counts"];
            let (Some(up), Some(down)) = (count(counts, "up"), count(counts, "down")) else {
                return label;
            };
            if up == 0 && down == 0 {
                return "No terms passed the cutoff".into();
            }
            let terms = |n: u64| {
                if n == 1 {
                    "1 term".to_owned()
                } else {
                    format!("{n} terms")
                }
            };
            let (up_side, down_side) = if words.chip {
                (
                    "genes near gained peaks".to_owned(),
                    "genes near lost peaks".to_owned(),
                )
            } else if atac {
                (
                    "genes near opened regions".to_owned(),
                    "genes near closed regions".to_owned(),
                )
            } else {
                let (higher, lower) = comparison.and_then(groups_of).unwrap_or(("", ""));
                (
                    format!("genes higher in {higher}"),
                    format!("genes higher in {lower}"),
                )
            };
            match (up, down) {
                (0, down) => format!("{} for {down_side}", terms(down)),
                (up, 0) => format!("{} for {up_side}", terms(up)),
                (up, down) => format!(
                    "{} for {up_side}, {} for {down_side}",
                    terms(up),
                    terms(down)
                ),
            }
        }
        GuidedStepId::NearbyGenes => {
            let facts = &step.facts;
            if figure.file.ends_with("places.png") {
                match facts["promoters"].as_f64() {
                    Some(share) => format!("{}% of the {things} sit at promoters", share.round()),
                    None => label,
                }
            } else {
                match (count(facts, "regions"), count(facts, "genes")) {
                    (Some(regions), Some(genes)) => {
                        format!("{regions} {things} near {genes} genes")
                    }
                    _ => label,
                }
            }
        }
        GuidedStepId::Motifs => {
            let Some(entry) = comparison_facts(step, comparison, &comparisons) else {
                return label;
            };
            if is_genome_figure(&figure.file) {
                let top: Vec<String> = entry["genome"]["top"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect();
                return if top.is_empty() {
                    "No motif stands out against the genome".into()
                } else {
                    format!("Across all {}: {} motifs", words.regions(), join_and(&top))
                };
            }
            if figure.file.contains("-bins-") {
                let bins = entry["bins"].as_array().map_or(0, |bins| {
                    bins.iter()
                        .filter(|bin| bin["label"].as_str() != Some("unchanged"))
                        .count()
                });
                return match count(entry, "changed") {
                    Some(changed) => format!("{changed} changed {things} in {bins} bins"),
                    None => label,
                };
            }
            let names = |key: &str| -> Vec<String> {
                entry[key]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect()
            };
            let opened = names("opened");
            let closed = names("closed");
            let listed = |names: &[String]| match names {
                [one] => one.clone(),
                [first, second, ..] => format!("{first} and {second}"),
                [] => String::new(),
            };
            if !opened.is_empty() {
                format!("Most {} {things}: {} motifs", words.up(), listed(&opened))
            } else if !closed.is_empty() {
                format!("Most {} {things}: {} motifs", words.down(), listed(&closed))
            } else {
                "No motif stands out in the most changed bins".into()
            }
        }
        _ => label,
    }
}

/// The changed step's cutoffs in words, for its figures' captions.
fn cutoffs_words(analysis: &GuidedAnalysis, step: &GuidedStep) -> Option<String> {
    if step.id != GuidedStepId::Changed {
        return None;
    }
    let cutoffs = analysis
        .steps
        .iter()
        .flat_map(|step| &step.requests)
        .find_map(|request| match request {
            QuickRequest::Differential { settings, .. } => Some(settings.cutoffs),
            _ => None,
        })?;
    let fold = 2f64.powf(cutoffs.lfc);
    Some(if cutoffs.lfc > 0.0 {
        format!(
            "adjusted p below {} and more than {}-fold",
            number(cutoffs.padj),
            number((fold * 100.0).round() / 100.0)
        )
    } else {
        format!("adjusted p below {}", number(cutoffs.padj))
    })
}

fn number(value: f64) -> String {
    let text = format!("{value}");
    text.strip_suffix(".0").map(str::to_owned).unwrap_or(text)
}

/// "Bulk ATAC-seq · Vehicle (3) and R1881 (3) · R1881 compared with
/// Vehicle".
fn subtitle(analysis: &GuidedAnalysis) -> String {
    let mut parts = vec![analysis.kind.label().to_owned()];
    // RT-qPCR and Western blot: the groups with their samples, each
    // against the reference.
    let samples = analysis
        .qpcr
        .as_deref()
        .map(|q| &q.samples)
        .or_else(|| analysis.blots.as_deref().map(|b| &b.samples));
    if let Some(samples) = samples {
        let factor = samples.group_factor.as_deref().unwrap_or("group");
        let mut groups: Vec<(String, usize)> = Vec::new();
        for row in samples.rows.iter().filter(|r| r.keep) {
            let group = row.factors.get(factor).cloned().unwrap_or_default();
            match groups.iter_mut().find(|(g, _)| *g == group) {
                Some((_, n)) => *n += 1,
                None => groups.push((group, 1)),
            }
        }
        let listed: Vec<String> = groups.iter().map(|(g, n)| format!("{g} ({n})")).collect();
        if !listed.is_empty() {
            parts.push(join_and(&listed));
        }
        let reference = analysis
            .steps
            .iter()
            .flat_map(|step| &step.requests)
            .find_map(|request| match request {
                QuickRequest::QpcrCompare { settings, .. } => settings.comparison.reference.clone(),
                _ => None,
            });
        if let Some(reference) = reference {
            parts.push(format!("each group against {reference}"));
        }
        return parts.join(" · ");
    }
    let differential = analysis
        .steps
        .iter()
        .flat_map(|step| &step.requests)
        .find_map(|request| match request {
            QuickRequest::Differential { settings, .. } => Some(settings),
            _ => None,
        });
    if let Some(settings) = differential {
        let design = serde_json::to_value(&settings.design).unwrap_or_default();
        if let Some(factor) = design["factors"].as_array().and_then(|f| f.first()) {
            let assignments: Vec<&str> = factor["assignments"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|pair| pair.get(1).and_then(Value::as_str))
                .collect();
            let groups: Vec<String> = factor["levels"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(|level| {
                    let n = assignments.iter().filter(|g| **g == level).count();
                    format!("{level} ({n})")
                })
                .collect();
            if !groups.is_empty() {
                parts.push(join_and(&groups));
            }
        }
        let compared: Vec<String> = settings
            .outputs
            .iter()
            .map(|o| {
                format!(
                    "{} compared with {}",
                    o.comparison.higher, o.comparison.lower
                )
            })
            .collect();
        if !compared.is_empty() {
            parts.push(compared.join("; "));
        }
    }
    parts.join(" · ")
}

fn join_and(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// "2026-12-06" → "6 December 2026".
pub(crate) fn long_date(date: &str) -> String {
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let mut parts = date.splitn(3, '-');
    match (
        parts.next().and_then(|y| y.parse::<u32>().ok()),
        parts.next().and_then(|m| m.parse::<usize>().ok()),
        parts.next().and_then(|d| d.parse::<u32>().ok()),
    ) {
        (Some(year), Some(month @ 1..=12), Some(day)) => {
            format!("{day} {} {year}", MONTHS[month - 1])
        }
        _ => date.to_owned(),
    }
}

/// A YAML string: JSON's quoting is also YAML's.
fn yaml(text: &str) -> String {
    serde_json::to_string(text).expect("a string always serializes")
}

/// `report-slides.qmd`: Quarto's PowerPoint output from Markdown alone, so
/// Quarto never starts R for it.
pub(crate) fn slides_text(deck: &Deck, date: &str) -> String {
    let mut out = format!(
        "---\ntitle: {}\nsubtitle: {}\nauthor: \"Made with Sandhill\"\ndate: {}\nformat:\n  pptx:\n    slide-level: 2\n---\n\n",
        yaml(&deck.title),
        yaml(&deck.subtitle),
        yaml(&long_date(date)),
    );
    for figure in &deck.figures {
        if Some(figure.number - 1) == deck.quality_slide {
            out.push_str("# Quality\n\n");
        }
        out.push_str(&format!(
            "## {}\n\n![{}]({})\n\n::: notes\n{}\n:::\n\n",
            guided::heading(&figure.title),
            guided::heading(&figure.caption),
            figure.file,
            figure.notes
        ));
    }
    for (title, paragraph) in &deck.methods {
        out.push_str(&format!(
            "## {}\n\n{}\n\n",
            guided::heading(title),
            paragraph.trim()
        ));
    }
    for (at, references) in deck.references.chunks(REFERENCES_PER_SLIDE).enumerate() {
        out.push_str(if at == 0 {
            "## References\n\n"
        } else {
            "## References (continued)\n\n"
        });
        for reference in references {
            out.push_str(&format!("- {reference}\n"));
        }
        out.push('\n');
    }
    out
}

/// `methods.txt`: the methods paragraphs and the references, to paste.
pub(crate) fn methods_text(deck: &Deck) -> String {
    let mut out = String::from("Methods\n\n");
    for (_, paragraph) in &deck.methods {
        out.push_str(paragraph.trim());
        out.push_str("\n\n");
    }
    if !deck.references.is_empty() {
        out.push_str("References\n\n");
        for reference in &deck.references {
            out.push_str(&plain(reference));
            out.push('\n');
        }
    }
    out
}

/// A reference's Markdown as plain text: no emphasis or link brackets.
fn plain(text: &str) -> String {
    text.replace('*', "")
        .replace("<https://", "https://")
        .replace(">.", ".")
        .replace('>', "")
}

/// Writes the slides' source, `methods.txt` and the scripts beside the
/// report `report`, and returns them for the Report step's outputs. Scripts
/// an earlier report wrote (`before`) and this one doesn't are removed.
pub(crate) fn write_beside(
    project: &Path,
    analysis: &GuidedAnalysis,
    report: &str,
    date: &str,
    compared: Option<&str>,
    compared_figure: Option<&GuidedFigure>,
    before: &[String],
) -> anyhow::Result<Vec<String>> {
    use anyhow::Context;
    let exists = |file: &str| project.join(file).is_file();
    let mut deck = deck(
        analysis,
        &Extras {
            compared,
            compared_figure,
            exists: &exists,
        },
    );
    let further = super::guide_work::report_figures(project)?;
    let first = deck.figures.last().map_or(2, |figure| figure.number + 1);
    for (number, figure) in (first..).zip(&further) {
        deck.figures.push(DeckFigure {
            number,
            step: GuidedStepId::Report,
            file: figure.file.clone(),
            label: figure.caption.clone(),
            comparison: None,
            title: "Further analysis".into(),
            caption: super::guide_work::figure_caption(analysis.kind, figure),
            script: None,
            notes: "Made in a notebook prepared with an AI assistant, outside the Guide’s tested steps.",
            quality: false,
        });
    }
    if !further.is_empty() {
        deck.methods.push((
            "Further analysis".into(),
            super::guide_work::MORE_METHODS.into(),
        ));
    }
    let slides = slides_file(report);
    let mut written = Vec::new();
    let mut write = |file: &str, text: &str| -> anyhow::Result<()> {
        let path = project.join(file);
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)
                .with_context(|| format!("cannot make {}", folder.display()))?;
        }
        crate::files::write_atomic(&path, text.as_bytes())
            .with_context(|| format!("cannot write {file}"))?;
        written.push(file.to_owned());
        Ok(())
    };
    write(&slides, &slides_text(&deck, date))?;
    write(METHODS, &methods_text(&deck))?;
    let notebooks = further
        .iter()
        .map(|figure| &figure.notebook.file)
        .collect::<std::collections::BTreeSet<_>>();
    for (file, mut text) in scripts(analysis, &deck) {
        if file == format!("{SCRIPTS}/README.txt") {
            for notebook in &notebooks {
                text.push_str(&format!(
                    "\n{}: notebook made with an AI assistant.\n",
                    notebook.trim_start_matches("notebooks/")
                ));
            }
        }
        write(&file, &text)?;
    }
    for notebook in notebooks {
        let source = super::folder::inside(project, notebook)?.canonicalize()?;
        anyhow::ensure!(
            source.starts_with(project),
            "Choose a notebook inside this analysis."
        );
        let file = format!("{SCRIPTS}/{}", notebook.trim_start_matches("notebooks/"));
        write(&file, &std::fs::read_to_string(source)?)?;
    }
    for old in before {
        let ours = old.starts_with(&format!("{SCRIPTS}/"))
            && (old.ends_with(".R") || old.ends_with(".txt") || old.ends_with(".qmd"));
        if ours && !written.contains(old) {
            let path = project.join(old);
            if path.is_file() {
                std::fs::remove_file(&path)
                    .with_context(|| format!("cannot remove the old {old}"))?;
            }
        }
    }
    Ok(written)
}

/// Lowercase letters and digits joined by dashes, for file names.
pub(crate) fn slug(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    let mut out = out.trim_end_matches('-').to_owned();
    if out.len() > 60 {
        out.truncate(60);
        out = out.trim_end_matches('-').to_owned();
    }
    if out.is_empty() { "figure".into() } else { out }
}

/// The scripts' files, relative to the project: the drawing functions,
/// one script per figure, the whole analysis and a README.
pub(crate) fn scripts(analysis: &GuidedAnalysis, deck: &Deck) -> Vec<(String, String)> {
    let files = table_files(analysis);
    let outputs = step_outputs(analysis);
    let mut written = vec![(
        format!("{SCRIPTS}/sandhill-figures.R"),
        FIGURES_R.to_owned(),
    )];
    let mut listed = Vec::new();
    for figure in &deck.figures {
        let Some(script) = &figure.script else {
            continue;
        };
        let Some(step) = analysis.steps.iter().find(|s| s.id == figure.step) else {
            continue;
        };
        if step.id == GuidedStepId::ReadQuality
            && let Some(drawn) = file_figure(&figure.file)
        {
            let copy = format!("{SCRIPTS}/{}", drawn.file);
            if !written.iter().any(|(file, _)| file == &copy) {
                written.push((copy, drawn.source.to_owned()));
            }
            listed.push(format!(
                "{}  slide {}: {}",
                script.trim_start_matches(&format!("{SCRIPTS}/")),
                figure.number,
                figure.label
            ));
            written.push((script.clone(), file_figure_script(figure, script, &drawn)));
            continue;
        }
        if let Some((function, table)) = read_quality_figure(step.id, &figure.file) {
            if !written
                .iter()
                .any(|(file, _)| file == &format!("{SCRIPTS}/{READ_QUALITY}"))
            {
                written.push((
                    format!("{SCRIPTS}/{READ_QUALITY}"),
                    READ_QUALITY_R.to_owned(),
                ));
            }
            listed.push(format!(
                "{}  slide {}: {}",
                script.trim_start_matches(&format!("{SCRIPTS}/")),
                figure.number,
                figure.label
            ));
            written.push((
                script.clone(),
                read_quality_script(figure, script, function, table),
            ));
            continue;
        }
        let Some(spec) = step
            .figures
            .iter()
            .find(|f| f.file == figure.file)
            .and_then(|f| figure_request(step, f))
        else {
            continue;
        };
        let Some(text) = figure_script(analysis.kind, figure, step, spec, &files, &outputs) else {
            continue;
        };
        listed.push(format!(
            "{}  slide {}: {}",
            script.trim_start_matches(&format!("{SCRIPTS}/")),
            figure.number,
            figure
                .caption
                .split(" · scripts/")
                .next()
                .unwrap_or(&figure.caption)
        ));
        written.push((script.clone(), text));
    }
    written.push((
        format!("{SCRIPTS}/{WHOLE}"),
        whole_analysis(analysis, &outputs),
    ));
    written.push((format!("{SCRIPTS}/README.txt"), readme(&listed)));
    written
}

fn readme(listed: &[String]) -> String {
    let mut out = String::from(
        "The scripts behind the report's figures, written by Sandhill with the report.\n\n\
         Run them in R from the project folder, for example:\n  source(\"scripts/00-whole-analysis.R\")\n\n\
         - sandhill-figures.R holds the drawing functions the figure scripts call. Each hands\n  \
         its named arguments to Sandhill's own drawing code in .sandhill/quick.R, the code\n  \
         the app ran, so a script draws what its step drew.\n\
         - Each figure's script is numbered as its slide in report-slides.pptx. It draws the\n  \
         figure again from the results its step saved, into results/redrawn/, and leaves\n  \
         the step's own picture as it is. Nearby genes' and Motifs' figures come out of\n  \
         their step's analysis, so their scripts run that step again.\n\
         - 00-whole-analysis.R runs every step again from the counts, as the Guide ran it,\n  \
         into results-again/. It never writes into results/. Compare what it makes with\n  \
         results/ to check the analysis.\n\n\
         The scripts need R and the packages the steps used; methods.txt names them with\n\
         their versions. Sandhill writes these files again each time you write the report,\n\
         so copy a script elsewhere before changing it.\n\n\
         Under \"How it looks\", a figure's script names the options set with Options… in\n\
         the Guide, Sandhill's own included: colours and group_colours, text_size, and as\n\
         the figure has them labelled, label_genes, dots, the axes' limits, group_titles,\n\
         title, genes_shown, gene_names, sample_names, terms, wrap, panel_titles,\n\
         every_sample, scale_limit and bars.\n\
         Change them and run the script again; NULL keeps Sandhill's choice.\n\n\
         The Signal's figures read the run's bigWig tracks with rtracklayer, from where the\n\
         analysis keeps them; `signal` names the tracks, the stretch and the genes drawn.\n\n\
         The figures' scripts:\n",
    );
    for line in listed {
        out.push_str(&format!("  {line}\n"));
    }
    out
}

/// Each table's file: the files loaded, and the results Find changed genes
/// saved.
fn table_files(analysis: &GuidedAnalysis) -> HashMap<String, String> {
    let mut files = HashMap::new();
    for request in analysis.steps.iter().flat_map(|step| &step.requests) {
        match request {
            QuickRequest::Load { file, name, .. }
            | QuickRequest::LoadGeoCounts { file, name, .. } => {
                files.entry(name.clone()).or_insert_with(|| file.clone());
            }
            QuickRequest::QpcrCompare { settings, .. } => {
                files.entry(settings.output.clone()).or_insert_with(|| {
                    if settings.blots {
                        sandhill_proto::BLOTS_COMPARE
                    } else {
                        sandhill_proto::QPCR_FOLD_CHANGES
                    }
                    .to_string()
                });
            }
            QuickRequest::Differential { settings, .. } => {
                let directory = settings.directory.trim_end_matches('/');
                for output in &settings.outputs {
                    files
                        .entry(output.name.clone())
                        .or_insert_with(|| format!("{directory}/{}.csv", output.name));
                }
                files
                    .entry(settings.normalized.clone())
                    .or_insert_with(|| format!("{directory}/{}.csv", settings.normalized));
            }
            _ => {}
        }
    }
    files
}

/// Every file the steps that ran requests made: what a run again must
/// write elsewhere.
fn step_outputs(analysis: &GuidedAnalysis) -> HashSet<String> {
    analysis
        .steps
        .iter()
        .filter(|step| !step.requests.is_empty())
        .flat_map(|step| step.outputs.iter().cloned())
        // RT-qPCR's tables are the daemon's, worked out from the wells: a
        // run again reads them where they are, and makes only R's fold
        // changes (and the figures) again.
        .filter(|file| {
            !file.starts_with("results/qpcr/") || file == sandhill_proto::QPCR_FOLD_CHANGES
        })
        .collect()
}

/// `path` sent into `into` when a step made it (or the folder it is in),
/// else as it is: the analysis's inputs and the pipeline's files stay.
fn moved(path: &str, outputs: &HashSet<String>, into: &str) -> String {
    let made = |p: &str| {
        outputs.contains(p)
            || outputs
                .iter()
                .any(|output| output.starts_with(&format!("{}/", p.trim_end_matches('/'))))
    };
    if path == "results" {
        return into.to_owned();
    }
    if let Some(rest) = path.strip_prefix("results/")
        && made(path)
    {
        return format!("{into}/{rest}");
    }
    path.to_owned()
}

fn moved_value(value: &mut Value, outputs: &HashSet<String>, into: &str) {
    match value {
        Value::String(text) => *text = moved(text, outputs, into),
        Value::Array(items) => items
            .iter_mut()
            .for_each(|item| moved_value(item, outputs, into)),
        Value::Object(map) => map
            .values_mut()
            .for_each(|item| moved_value(item, outputs, into)),
        _ => {}
    }
}

/// The whole analysis again: the done steps' recorded requests in order,
/// writing into `results-again/`.
fn whole_analysis(analysis: &GuidedAnalysis, outputs: &HashSet<String>) -> String {
    let mut out = String::from(if analysis.kind == GuidedKind::WesternBlot {
        "# The analysis again, every step R ran as the Guide ran it: Normalise's\n\
         # figures and Compare groups' tests and figures, from results/blots/.\n\
         # Sandhill worked those tables out itself from the imager's pictures\n\
         # (results/blots/bands.tsv): each band divided by its lane's loading\n\
         # control, the lanes of one sample averaged on the log2 scale.\n\
         # It writes into results-again/ and never into results/; compare the two\n\
         # to check the analysis. Run it in R from the project folder:\n\
         #   source(\"scripts/00-whole-analysis.R\")\n\n\
         source(\".sandhill/quick.R\")\n\
         dir.create(\"results-again\", showWarnings = FALSE)\n"
    } else if analysis.kind == GuidedKind::Rtqpcr {
        "# The analysis again, every step R ran as the Guide ran it: Compare groups'\n\
         # tests and the figures, from results/qpcr/samples.tsv. Sandhill worked that\n\
         # table out itself from the wells (results/qpcr/wells.tsv): each sample's\n\
         # wells averaged, weighted by efficiency, against its reference genes.\n\
         # It writes into results-again/ and never into results/; compare the two\n\
         # to check the analysis. Run it in R from the project folder:\n\
         #   source(\"scripts/00-whole-analysis.R\")\n\n\
         source(\".sandhill/quick.R\")\n\
         dir.create(\"results-again\", showWarnings = FALSE)\n"
    } else {
        "# The whole analysis again, every step from the counts as the Guide ran it.\n\
         # It writes into results-again/ and never into results/; compare the two\n\
         # to check the analysis. Run it in R from the project folder:\n\
         #   source(\"scripts/00-whole-analysis.R\")\n\
         # It takes as long as the steps took.\n\n\
         source(\".sandhill/quick.R\")\n\
         dir.create(\"results-again\", showWarnings = FALSE)\n"
    });
    for step in guided::completed_steps(analysis) {
        if step.requests.is_empty() {
            continue;
        }
        out.push_str(&format!("\n# {}\n", step.id.label_in(analysis.kind)));
        for request in &step.requests {
            let Ok(mut value) = serde_json::to_value(request) else {
                continue;
            };
            if let QuickRequest::Plot {
                plot: QuickPlot::Volcano,
                settings,
                ..
            } = request
                && !settings.regions
                && settings.label_beyond_threshold.is_none()
            {
                value["settings"]["label_beyond_threshold"] = Value::Bool(false);
            }
            moved_value(&mut value, outputs, AGAIN);
            let Ok(json) = serde_json::to_string(&value) else {
                continue;
            };
            out.push_str(&format!(
                "sandhill_quick(jsonlite::fromJSON({}, simplifyVector = FALSE))\n",
                r_single(&json)
            ));
        }
    }
    out
}

/// An R string in single quotes.
fn r_single(text: &str) -> String {
    format!("'{}'", text.replace('\\', "\\\\").replace('\'', "\\'"))
}

/// An R string in double quotes.
fn r_string(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A JSON value as R: lists for arrays and objects, as Sandhill reads its
/// requests.
fn r_value(value: &Value) -> String {
    match value {
        Value::Null => "NULL".into(),
        Value::Bool(true) => "TRUE".into(),
        Value::Bool(false) => "FALSE".into(),
        Value::Number(n) => n.to_string(),
        Value::String(text) => r_string(text),
        Value::Array(items) => format!(
            "list({})",
            items.iter().map(r_value).collect::<Vec<_>>().join(", ")
        ),
        Value::Object(map) => format!(
            "list({})",
            map.iter()
                .filter(|(_, v)| !v.is_null())
                .map(|(k, v)| format!("{} = {}", r_name(k), r_value(v)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

/// A name R takes as it is, else quoted in backticks.
fn r_name(name: &str) -> String {
    let plain = name.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.');
    if plain {
        name.to_owned()
    } else {
        format!("`{}`", name.replace('`', "\\`"))
    }
}

/// The scripts' names for the recorded settings' (`sandhill_names` in
/// `sandhill-figures.R` turns them back).
fn script_name(key: &str) -> &str {
    match key {
        "gene" => "ids",
        "fc" => "fold_change",
        "padj" => "adjusted_p",
        "mean" => "average",
        "mean_log" => "average_is_log",
        "group_levels" => "group_order",
        "shape_levels" => "shape_order",
        "label" => "labels",
        "plot_batch" => "batch",
        "expression_table" => "expression",
        other => other,
    }
}

/// The settings a figure script names first, in this order; the rest
/// follow by name.
const ARGUMENT_ORDER: &[&str] = &[
    "gene",
    "fc",
    "padj",
    "mean",
    "mean_log",
    "label",
    "comparison",
    "cutoffs",
    "expression_table",
    "samples",
    "groups",
    "group_levels",
    "group_name",
    "heatmap_annotations",
    "shapes",
    "shape_levels",
    "shape_name",
    "values",
];

/// The drawing function for each kind of plot, in `sandhill-figures.R`.
fn plot_function(plot: &str) -> Option<(&'static str, bool)> {
    Some(match plot {
        "library_sizes" => ("library_sizes_plot", true),
        "count_distribution" => ("count_distribution_plot", true),
        "pca" => ("pca_plot", true),
        "correlation" => ("sample_correlation_plot", true),
        "variable_heatmap" => ("variable_heatmap", true),
        "gene_by_group" => ("gene_by_group_plot", true),
        "volcano" => ("volcano_plot", true),
        "ma" => ("ma_plot", true),
        "results_heatmap" => ("changed_heatmap", true),
        "up_down" => ("up_down_plot", true),
        "enrichment_dot" => ("pathway_dot_plot", false),
        "enrichment_bar" => ("pathway_bar_plot", false),
        "gsea_volcano" => ("gsea_volcano_plot", false),
        "gsea_ridge" => ("gsea_ridge_plot", false),
        "gsea_bar" => ("gsea_bar_plot", false),
        "enrich_dot" => ("terms_dot_plot", true),
        "enrich_bar" => ("terms_bar_plot", true),
        "signal_view" => ("signal_plot", true),
        "signal_top" => ("most_changed_signal_plot", true),
        "qpcr_reference_cq" => ("qpcr_reference_genes_plot", true),
        "qpcr_stability" => ("qpcr_stability_plot", true),
        "qpcr_by_group" => ("qpcr_targets_plot", true),
        "qpcr_fold_changes" => ("qpcr_fold_changes_plot", true),
        "blot_loading" => ("blot_loading_plot", true),
        "blot_housekeeping" => ("blot_housekeeping_plot", true),
        "blot_linear" => ("blot_linear_plot", true),
        _ => return None,
    })
}

/// One figure's script: a named call to its drawing function.
fn figure_script(
    kind: GuidedKind,
    figure: &DeckFigure,
    step: &GuidedStep,
    request: &QuickRequest,
    files: &HashMap<String, String>,
    outputs: &HashSet<String>,
) -> Option<String> {
    let script = figure.script.as_deref()?;
    let stem = Path::new(script).file_stem()?.to_str()?;
    let target = format!("{REDRAWN}/{stem}.png");
    let mut args: Vec<(String, String)> = Vec::new();
    // The figure's options (Options… in the Guide), after the settings.
    let mut look: Vec<(String, String, &'static str)> = Vec::new();
    let (function, note) = match request {
        QuickRequest::Plot {
            plot: kind,
            table,
            settings: recorded,
            ..
        } => {
            look = look_args(*kind, recorded);
            let plot = serde_json::to_value(kind).ok()?.as_str()?.to_owned();
            let settings = recorded;
            let (function, load) = plot_function(&plot)?;
            if load {
                args.push(("table".into(), r_string(files.get(table)?)));
            } else {
                args.push(("result".into(), r_string(table)));
            }
            let settings = serde_json::to_value(settings).ok()?;
            let mut keys: Vec<(&String, &Value)> = settings.as_object()?.iter().collect();
            // The columns and the comparison first, as a reader looks for them.
            let rank = |key: &str| {
                ARGUMENT_ORDER
                    .iter()
                    .position(|first| *first == key)
                    .unwrap_or(ARGUMENT_ORDER.len())
            };
            keys.sort_by_key(|(key, _)| rank(key));
            for (key, value) in keys {
                if matches!(
                    key.as_str(),
                    "figure" | "colours" | "label_beyond_threshold"
                ) {
                    continue;
                }
                let skip = value.is_null()
                    || value == &Value::Bool(false)
                    || value.as_array().is_some_and(Vec::is_empty);
                if skip {
                    continue;
                }
                // RT-qPCR's figures: the reference group, and the tests'
                // table read from its file.
                if key == "qpcr" {
                    if let Some(reference) = value["reference"].as_str() {
                        args.push(("reference".into(), r_string(reference)));
                    }
                    if let Some(tests) = value["tests"].as_str() {
                        args.push(("tests".into(), r_string(files.get(tests)?)));
                    }
                    // A Western blot's measure, and the fixed point.
                    if let Some(measure) = value["measure"].as_str() {
                        args.push(("measure".into(), r_string(measure)));
                    }
                    if value["fixed"].as_bool() == Some(true) {
                        args.push(("fixed".into(), "TRUE".into()));
                    }
                    continue;
                }
                let text = match key.as_str() {
                    "groups" | "shapes" => groups(value)?,
                    "expression_table" => r_string(files.get(value.as_str()?)?),
                    _ => r_value(value),
                };
                args.push((script_name(key).to_owned(), text));
            }
            (
                function,
                "Draws the figure again from the results its step saved; nothing is analysed again.",
            )
        }
        QuickRequest::AtacNearby { table, settings } => {
            let mut value = serde_json::to_value(settings).ok()?;
            moved_value(&mut value, outputs, REDRAWN);
            args.push(("table".into(), r_string(files.get(table)?)));
            args.push(("settings".into(), r_value(&value)));
            (
                "nearby_genes",
                "Its figures come out of Nearby genes' analysis, so this runs the step again,\n# writing into results/redrawn/ (seconds).",
            )
        }
        QuickRequest::AtacMotifs { settings, .. } if is_genome_figure(&figure.file) => {
            // Motifs against the genome: drawn again from the table the
            // step saved (Q903-Q908).
            let entry = step.facts["comparisons"]
                .as_array()?
                .iter()
                .find(|entry| entry["table"].as_str() == Some(settings.output.as_str()))?;
            let genome = &entry["genome"];
            args.push((
                "table".into(),
                r_string(&format!(
                    "{}/{}",
                    settings.directory,
                    sandhill_proto::ATAC_MOTIFS_GENOME_TABLE
                )),
            ));
            args.push(("regions".into(), genome["regions"].as_u64()?.to_string()));
            args.push((
                "open_regions".into(),
                genome["open_regions"].as_u64()?.to_string(),
            ));
            (
                "motifs_genome_plot",
                "Draws the figure again from the table its step saved; nothing is analysed again.",
            )
        }
        QuickRequest::AtacMotifs { table, settings } => {
            let mut value = serde_json::to_value(settings).ok()?;
            moved_value(&mut value, outputs, REDRAWN);
            args.push(("table".into(), r_string(files.get(table)?)));
            args.push(("settings".into(), r_value(&value)));
            (
                "motifs",
                "Its figures come out of Motifs' analysis, so this runs the step again,\n# writing into results/redrawn/ (minutes).",
            )
        }
        _ => return None,
    };
    args.push(("file".into(), r_string(&target)));
    let what = match &figure.comparison {
        Some(c) => format!("{} · {c}", figure.label),
        None => figure.label.clone(),
    };
    let mut out = format!(
        "# Slide {}: {what} ({})\n# {note}\n# Run it in R from the project folder:\n#   source({})\n\nsource(\"scripts/sandhill-figures.R\")\n\n{function}(\n",
        figure.number,
        step.id.label_in(kind),
        r_string(script),
    );
    let file = args.pop()?;
    for (name, value) in &args {
        out.push_str(&format!("  {name} = {value},\n"));
    }
    if !look.is_empty() {
        out.push_str("  # How it looks (Options… in the Guide). Change these and run again.\n");
        for (name, value, note) in &look {
            let line = format!("  {name} = {value},");
            if note.is_empty() {
                out.push_str(&format!("{line}\n"));
            } else {
                out.push_str(&format!("{line:<44}# {note}\n"));
            }
        }
    }
    out.push_str(&format!("  {} = {}\n)\n", file.0, file.1));
    Some(out)
}

/// An R character vector, or `NULL` when empty.
fn r_strings(items: &[String]) -> String {
    if items.is_empty() {
        return "NULL".into();
    }
    let items: Vec<String> = items.iter().map(|item| r_string(item)).collect();
    format!("c({})", items.join(", "))
}

fn r_number(value: Option<f64>) -> String {
    value.map_or_else(|| "NULL".into(), |n| format!("{n}"))
}

/// A figure's options as its script's named arguments, Sandhill's
/// included, so a reader sees every one (`docs/design/figure-options-plan.md`,
/// section 4); `sandhill_settings()` in `sandhill-figures.R` gathers them
/// back.
fn look_args(plot: QuickPlot, settings: &QuickSettings) -> Vec<(String, String, &'static str)> {
    let Some(options) = sandhill_proto::figure_options(plot) else {
        return Vec::new();
    };
    let drawn = QuickFigure::drawn(plot, settings);
    let colours = settings.colours.clone().unwrap_or_default();
    let pair = |pair: &Option<(String, String)>| {
        pair.as_ref().map_or_else(
            || "NULL".into(),
            |(a, b)| r_strings(&[a.clone(), b.clone()]),
        )
    };
    let mut out = Vec::new();
    for option in options {
        if plot == QuickPlot::Ma
            && (settings.regions || settings.label_beyond_threshold.is_none())
            && matches!(
                option,
                FigureOption::Labelled | FigureOption::LabelGenes | FigureOption::OnlyNamedGenes
            )
        {
            continue;
        }
        let (name, value, note) = match option {
            FigureOption::Colours => (
                "colours",
                format!(
                    "c(higher = {}, higher_light = {}, lower = {},\n              lower_light = {}, unchanged = {})",
                    r_string(&colours.higher),
                    r_string(&colours.higher_light),
                    r_string(&colours.lower),
                    r_string(&colours.lower_light),
                    r_string(&colours.unchanged)
                ),
                "",
            ),
            FigureOption::Labelled => (
                "labelled",
                r_number(drawn.labelled.map(f64::from)),
                if settings.regions {
                    "regions labelled on each side"
                } else if plot == QuickPlot::GseaVolcano {
                    "gene sets labelled on each side"
                } else if settings.label_beyond_threshold == Some(true) {
                    "genes beyond the fold-change cutoff on each side"
                } else {
                    "significant genes labelled on each side"
                },
            ),
            FigureOption::LabelGenes => (
                "label_genes",
                r_strings(&drawn.label_genes),
                "also labelled, by name",
            ),
            FigureOption::TextSize => ("text_size", r_number(drawn.text_size), "points"),
            FigureOption::Dots => (
                "dots",
                r_string(match drawn.dots {
                    Some(QuickDots::ByAverage) => "by average",
                    Some(QuickDots::Small) => "small",
                    Some(QuickDots::Large) => "large",
                    _ => "medium",
                }),
                if plot == QuickPlot::Volcano && sandhill_proto::has_average(settings) {
                    "or \"small\", \"medium\", \"large\""
                } else {
                    "\"small\", \"medium\" or \"large\""
                },
            ),
            FigureOption::FoldChangeLimit => (
                "fold_change_limit",
                r_number(drawn.fold_change_limit),
                "NULL: automatic, the same both sides",
            ),
            FigureOption::SignificanceLimit => (
                "significance_limit",
                r_number(drawn.significance_limit),
                "NULL: automatic",
            ),
            FigureOption::GroupTitles => ("group_titles", pair(&drawn.group_titles), ""),
            FigureOption::Title => (
                "title",
                drawn
                    .title
                    .as_deref()
                    .map_or_else(|| "NULL".into(), r_string),
                if plot == QuickPlot::Volcano {
                    "NULL: no title"
                } else {
                    "NULL: Sandhill's title"
                },
            ),
            FigureOption::GenesShown => (
                "genes_shown",
                r_number(drawn.genes_shown.map(f64::from)),
                "on each side",
            ),
            FigureOption::OnlyNamedGenes => (
                "only_named_genes",
                r_bool(drawn.only_named_genes.unwrap_or(true)),
                "FALSE: show an ID when there is no gene name",
            ),
            FigureOption::GeneNames => ("gene_names", r_bool(drawn.gene_names.unwrap_or(true)), ""),
            FigureOption::SampleNames => (
                "sample_names",
                r_bool(drawn.sample_names.unwrap_or(true)),
                "",
            ),
            FigureOption::Terms => (
                "terms",
                r_number(drawn.terms.map(f64::from)),
                "on each side",
            ),
            FigureOption::Wrap => (
                "wrap",
                r_number(drawn.wrap.map(f64::from)),
                "letters before a term name wraps",
            ),
            FigureOption::PanelTitles => (
                "panel_titles",
                pair(&drawn.panel_titles),
                "NULL: Sandhill's, \"Higher in\" each group",
            ),
            FigureOption::Bars => (
                "bars",
                r_bool(drawn.bars.unwrap_or(false)),
                "TRUE: a bar for each mean; FALSE: a line, every sample a dot either way",
            ),
            FigureOption::Tracks => (
                "every_sample",
                r_bool(drawn.every_sample.unwrap_or(false)),
                "TRUE: each sample under its group",
            ),
            FigureOption::ScaleLimit => (
                "scale_limit",
                r_number(drawn.scale_limit),
                "NULL: fitted to the highest point shown",
            ),
            // Which factor coloured and shaped the samples (Q1363): its
            // samples' levels are the `groups` and `shapes` above.
            FigureOption::ColourBy => (
                "colour_by",
                drawn
                    .colour_by
                    .as_deref()
                    .map_or_else(|| "NULL".into(), r_string),
                "the factor of the groups above; NULL: the grouping",
            ),
            FigureOption::HeatmapFactors => (
                "heatmap_factors",
                r_strings(&drawn.heatmap_factors),
                "sample colour bars, in order; NULL: the grouping",
            ),
            FigureOption::ShapeBy => (
                "shape_by",
                drawn
                    .shape_by
                    .as_deref()
                    .map_or_else(|| "NULL".into(), r_string),
                "the factor of the shapes above; NULL: one shape",
            ),
        };
        out.push((name.to_string(), value, note));
        if *option == FigureOption::Labelled
            && matches!(plot, QuickPlot::Volcano | QuickPlot::Ma)
            && !settings.regions
        {
            // An older saved volcano can still be redrawn with its original rule.
            out.push((
                "label_beyond_threshold".into(),
                r_bool(settings.label_beyond_threshold == Some(true)),
                "",
            ));
        }
        if *option == FigureOption::Colours && !colours.factor_palettes.is_empty() {
            out.push((
                "factor_palettes".into(),
                r_value(&serde_json::json!(colours.factor_palettes)),
                "",
            ));
        }
        if *option == FigureOption::Colours
            && (!settings.heatmap_annotations.is_empty() || !colours.factor_palettes.is_empty())
        {
            // Keep the project defaults for any factor without its own palette.
            out.push((
                "colour_scheme".into(),
                r_value(&serde_json::json!(colours.scheme)),
                "",
            ));
            let groups: Vec<_> = colours
                .groups
                .iter()
                .map(|(name, colour)| format!("{} = {}", r_name(name), r_string(colour)))
                .collect();
            if !groups.is_empty() {
                out.push((
                    "group_colours".into(),
                    format!("c({})", groups.join(", ")),
                    "",
                ));
            }
        } else if *option == FigureOption::Colours && sandhill_proto::shows_groups(plot) {
            // Each group's colour as drawn, by its name.
            let names = sandhill_proto::group_names(settings);
            let groups: Vec<String> = names
                .iter()
                .enumerate()
                .map(|(at, group)| {
                    format!(
                        "{} = {}",
                        r_name(group),
                        r_string(&colours.group(group, at, names.len()))
                    )
                })
                .collect();
            if !groups.is_empty() {
                out.push((
                    "group_colours".into(),
                    format!("c({})", groups.join(", ")),
                    "",
                ));
            }
        }
    }
    out
}

fn r_bool(value: bool) -> String {
    if value { "TRUE" } else { "FALSE" }.into()
}

/// An ATAC-seq Read quality figure's script: its function called with the
/// measurement tables Read quality saved.
fn read_quality_script(
    figure: &DeckFigure,
    script: &str,
    function: &str,
    table: Option<&str>,
) -> String {
    let stem = Path::new(script)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("figure");
    let read = |file: &str, columns: &str| {
        format!(
            "read.delim(file.path(tables, {}), quote = \"\", check.names = FALSE,\n             na.strings = character(), colClasses = {columns})",
            r_string(file)
        )
    };
    let mut out = format!(
        "# Slide {}: {} (Read quality)\n# Draws the figure again from the measurements Read quality saved; nothing is\n# analysed again. Run it in R from the project folder:\n#   source({})\n\nsource(\"scripts/{READ_QUALITY}\")\n\ntables <- {}\nsamples <- {}\ndir.create({}, recursive = TRUE, showWarnings = FALSE)\n\n{function}(\n",
        figure.number,
        figure.label,
        r_string(script),
        r_string(READ_QUALITY_TABLES),
        read(
            "samples.tsv",
            "c(sample = \"character\", group = \"character\")"
        ),
        r_string(REDRAWN),
    );
    if let Some(table) = table {
        let name = if table == "fragment_sizes.tsv" {
            "sizes"
        } else {
            "profile"
        };
        out.push_str(&format!(
            "  {name} = {},\n",
            read(table, "c(sample = \"character\")")
        ));
    }
    out.push_str(&format!(
        "  samples = samples,\n  file = {}\n)\n",
        r_string(&format!("{REDRAWN}/{stem}.png"))
    ));
    out
}

/// Sample and group pairs as a named vector: `c("A_1" = "A")`.
fn groups(value: &Value) -> Option<String> {
    let pairs: Option<Vec<String>> = value
        .as_array()?
        .iter()
        .map(|pair| {
            let pair = pair.as_array()?;
            Some(format!(
                "{} = {}",
                r_string(pair.first()?.as_str()?),
                r_string(pair.get(1)?.as_str()?)
            ))
        })
        .collect();
    Some(format!("c({})", pairs?.join(", ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs_are_plain_and_short() {
        assert_eq!(slug("Volcano R1881 vs Vehicle"), "volcano-r1881-vs-vehicle");
        assert_eq!(
            slug("Each gene’s mean count, both ways"),
            "each-gene-s-mean-count-both-ways"
        );
        assert_eq!(slug("…"), "figure");
        assert!(slug(&"long ".repeat(40)).len() <= 60);
    }

    #[test]
    fn a_run_again_writes_what_steps_made_elsewhere() {
        let outputs: HashSet<String> = [
            "results/de.csv".to_owned(),
            "results/nearby/regions_nearby.csv".to_owned(),
        ]
        .into();
        assert_eq!(moved("results", &outputs, AGAIN), "results-again");
        assert_eq!(
            moved("results/de.csv", &outputs, AGAIN),
            "results-again/de.csv"
        );
        assert_eq!(
            moved("results/nearby", &outputs, AGAIN),
            "results-again/nearby"
        );
        assert_eq!(
            moved("results/peaks/region_counts.tsv", &outputs, AGAIN),
            "results/peaks/region_counts.tsv",
            "the pipeline's counts are read where they are"
        );
        assert_eq!(moved("data/counts.csv", &outputs, AGAIN), "data/counts.csv");
    }

    #[test]
    fn values_read_back_as_sandhill_records_them() {
        let value = serde_json::json!({"samples": ["A", "B"], "cutoffs": {"padj": 0.05, "lfc": 1.0},
                                       "note": "say \"hi\"\n", "missing": null, "on": true});
        assert_eq!(
            r_value(&value),
            r#"list(cutoffs = list(lfc = 1.0, padj = 0.05), note = "say \"hi\"\n", on = TRUE, samples = list("A", "B"))"#
        );
        assert_eq!(
            groups(&serde_json::json!([["A_1", "A"], ["B 1", "B"]])).unwrap(),
            r#"c("A_1" = "A", "B 1" = "B")"#
        );
    }

    #[test]
    fn dates_read_in_words() {
        assert_eq!(long_date("2026-12-06"), "6 December 2026");
        assert_eq!(long_date("someday"), "someday");
    }

    /// RT-qPCR's slides and scripts (western-qpcr-plan, section 15): the
    /// targets' figure drawn again from the saved tables with the tests'
    /// p-values, and the whole analysis again reading the daemon's tables
    /// where they are, writing only R's fold changes into results-again/.
    #[test]
    fn an_rtqpcr_analysis_has_its_slides_and_scripts() {
        use sandhill_proto::{
            GuidedStatus, ImageComparison, QPCR_FOLD_CHANGES, QPCR_REFERENCE_CQ, QPCR_SAMPLES,
            QPCR_STABILITY, QpcrCompareSettings, QpcrPlotSettings,
        };
        let mut analysis = GuidedAnalysis {
            version: 1,
            kind: GuidedKind::Rtqpcr,
            language: GuidedLanguage::R,
            name: "LNCaP qPCR".into(),
            inputs: Vec::new(),
            reads: None,
            imaging: None,
            qpcr: Some(Box::default()),
            blots: None,
            geo_symbol_package: None,
            steps: GuidedKind::Rtqpcr
                .steps()
                .iter()
                .map(|id| GuidedStep::new(*id))
                .collect(),
            report_file: None,
            report_sha256: None,
            design: None,
            figure_colours: None,
        };
        let levels = vec!["Vehicle".to_string(), "R1881".to_string()];
        let settings = |tests: Option<&str>| {
            Box::new(QuickSettings {
                group_levels: levels.clone(),
                groups: vec![
                    ("V1".into(), "Vehicle".into()),
                    ("R1".into(), "R1881".into()),
                ],
                qpcr: Some(Box::new(QpcrPlotSettings {
                    reference: Some("Vehicle".into()),
                    tests: tests.map(str::to_owned),
                    ..QpcrPlotSettings::default()
                })),
                ..QuickSettings::default()
            })
        };
        let load = |file: &str, name: &str| QuickRequest::Load {
            file: file.into(),
            sheet: None,
            name: name.into(),
        };
        let figure = |file: &str, label: &str, plot: QuickPlot, table: &str| GuidedFigure {
            file: file.into(),
            label: label.into(),
            plot: Some(plot),
            table: Some(table.into()),
        };
        for step in &mut analysis.steps {
            step.status = GuidedStatus::Done;
            match step.id {
                GuidedStepId::ReferenceGenes => {
                    step.sentence = Some("GAPDH, HPRT1 and TBP, all steady".into());
                    step.requests = vec![
                        load(QPCR_REFERENCE_CQ, "qpcr_reference_cq"),
                        load(QPCR_STABILITY, "qpcr_stability"),
                        QuickRequest::Plot {
                            plot: QuickPlot::QpcrReferenceCq,
                            table: "qpcr_reference_cq".into(),
                            settings: settings(None),
                            output: None,
                        },
                    ];
                    step.outputs = vec![
                        QPCR_REFERENCE_CQ.into(),
                        QPCR_STABILITY.into(),
                        QPCR_SAMPLES.into(),
                    ];
                    step.set_figures(vec![figure(
                        "results/figures/reference-genes-cq-by-group.png",
                        "Each reference gene, by group",
                        QuickPlot::QpcrReferenceCq,
                        "qpcr_reference_cq",
                    )]);
                }
                GuidedStepId::CompareGroups => {
                    step.sentence =
                        Some("KLK3 is 32 times Vehicle with R1881 (95% interval 25 to 42).".into());
                    step.facts = serde_json::json!({"reference": "Vehicle"});
                    step.requests = vec![
                        load(QPCR_SAMPLES, "qpcr_samples"),
                        QuickRequest::QpcrCompare {
                            table: "qpcr_samples".into(),
                            settings: Box::new(QpcrCompareSettings {
                                output: "qpcr_fold_changes".into(),
                                file: QPCR_FOLD_CHANGES.into(),
                                comparison: ImageComparison {
                                    reference: Some("Vehicle".into()),
                                    ..ImageComparison::default()
                                },
                                group_levels: levels.clone(),
                                blots: false,
                            }),
                        },
                        QuickRequest::Plot {
                            plot: QuickPlot::QpcrByGroup,
                            table: "qpcr_samples".into(),
                            settings: settings(Some("qpcr_fold_changes")),
                            output: None,
                        },
                    ];
                    step.outputs = vec![QPCR_FOLD_CHANGES.into()];
                    step.set_figures(vec![figure(
                        "results/figures/compare-groups-by-group.png",
                        "Each target, by group",
                        QuickPlot::QpcrByGroup,
                        "qpcr_samples",
                    )]);
                }
                GuidedStepId::Report => step.status = GuidedStatus::NotRun,
                _ => {}
            }
        }
        let deck = deck(
            &analysis,
            &Extras {
                compared: None,
                compared_figure: None,
                exists: &|_| true,
            },
        );
        let titles = deck.slide_titles();
        assert!(
            titles
                .iter()
                .any(|t| t == "KLK3 is 32 times Vehicle with R1881 (95% interval 25 to 42)"),
            "{titles:?}"
        );
        assert!(
            titles
                .iter()
                .any(|t| t == "Reference genes: GAPDH, HPRT1 and TBP, all steady"),
            "{titles:?}"
        );
        let files: HashMap<String, String> = scripts(&analysis, &deck).into_iter().collect();
        let targets = deck
            .figures
            .iter()
            .find(|f| f.label == "Each target, by group")
            .and_then(|f| f.script.clone())
            .expect("the targets' figure has a script");
        let script = &files[&targets];
        for part in [
            "qpcr_targets_plot(\n",
            "table = \"results/qpcr/samples.tsv\"",
            "reference = \"Vehicle\"",
            "tests = \"results/qpcr/fold-changes.tsv\"",
            "bars = FALSE",
        ] {
            assert!(script.contains(part), "{part}: {script}");
        }
        let whole = &files["scripts/00-whole-analysis.R"];
        assert!(
            whole.contains("\"file\":\"results/qpcr/samples.tsv\""),
            "{whole}"
        );
        assert!(
            whole.contains("\"file\":\"results/qpcr/reference-genes.tsv\""),
            "{whole}"
        );
        assert!(
            whole.contains("\"file\":\"results-again/qpcr/fold-changes.tsv\""),
            "{whole}"
        );
        assert!(!whole.contains("results-again/qpcr/samples.tsv"), "{whole}");
        assert!(
            whole.contains("Sandhill worked that\n# table out itself from the wells"),
            "{whole}"
        );
        assert!(files["scripts/sandhill-figures.R"].contains("qpcr_targets_plot <- function"));
    }

    /// The made-up LNCaP-style ATAC-seq study's record, as the Guide saved
    /// it: every step done, one comparison.
    fn atac() -> GuidedAnalysis {
        serde_json::from_str(include_str!(
            "../../../../tests/fixtures/report-atac-record.json"
        ))
        .unwrap()
    }

    #[test]
    fn the_report_places_what_the_steps_saved_and_runs_nothing_heavy() {
        let analysis = atac();
        let gone = "results/figures/nearby-genes-distance.png";
        let report =
            guided::report_text_in(&analysis, "2026-12-06", None, None, &|file| file != gone);
        assert!(
            report.contains("code-summary: \"Code (not run here)\""),
            "{report}"
        );
        assert!(report.contains("The figures and tables are the ones each step saved"));
        assert!(report.contains("## Find changed regions\n"));
        assert!(!report.contains("## Find changed genes\n"));
        assert!(
            !report.contains("source(\".sandhill/quick.R\")"),
            "no setup runs"
        );
        assert!(report.contains(
            "![Volcano · R1881 vs Vehicle](results/figures/find-changed-genes-volcano-r1881-vs-vehicle-f5f6a7cab0bf.png)"
        ));
        assert!(report.contains(
            "![Motifs by bin · R1881 vs Vehicle](results/figures/motifs-heatmap-motifs_region_counts_deseq2_R1881_vs_Vehicle.png)"
        ));
        assert!(
            report.contains("*Missing: Distance to the nearest gene start"),
            "{report}"
        );
        for chunk in report.split("```{r}").skip(1) {
            let chunk = chunk.split("```").next().unwrap();
            assert!(
                chunk.contains("#| eval: false") || chunk.contains("knitr::kable("),
                "{chunk}"
            );
        }
        assert!(
            report
                .contains("utils::read.csv(\"results/region_counts_deseq2_R1881_vs_Vehicle.csv\"")
        );
    }

    /// The Signal's figures (genome-browser-plan, section 6, Q944): two
    /// saved from the tab and the step's own picture, all from the same
    /// table, each placed in the report, on its own slide and with its own
    /// script naming what it draws.
    #[test]
    fn the_signals_figures_are_placed_each_with_its_own_script() {
        let mut analysis = atac();
        let step = analysis
            .steps
            .iter_mut()
            .find(|s| s.id == GuidedStepId::Changed)
            .unwrap();
        let (table, base) = step
            .requests
            .iter()
            .find_map(|r| match r {
                QuickRequest::Plot {
                    plot: QuickPlot::Volcano,
                    table,
                    settings,
                    ..
                } => Some((table.clone(), (**settings).clone())),
                _ => None,
            })
            .unwrap();
        let track = |group: &str, sample: Option<&str>| sandhill_proto::QuickSignalTrack {
            group: group.into(),
            sample: sample.map(str::to_owned),
            path: format!(
                "results/pipeline/bwa/merged_replicate/bigwig/{}.mRp.clN.bigWig",
                sample.unwrap_or(group)
            ),
            control: None,
            scale: None,
        };
        let tracks = vec![track("Vehicle", None), track("R1881", None)];
        let signal = |plot: QuickPlot, name: &str, start: u32| {
            let mut settings = base.clone();
            settings.figure = None;
            settings.signal = Some(Box::new(sandhill_proto::QuickSignal {
                name: name.into(),
                place: (plot == QuickPlot::SignalView).then(|| sandhill_proto::SignalPlace {
                    chromosome: "chr19".into(),
                    start,
                    end: start + 44_000,
                    detail: 32,
                }),
                tracks: tracks.clone(),
                regions: (plot == QuickPlot::SignalTop).then_some(6),
                ..Default::default()
            }));
            QuickRequest::Plot {
                plot,
                table: table.clone(),
                settings: Box::new(settings),
                output: None,
            }
        };
        let figures = [
            (QuickPlot::SignalTop, "", "signal-most-changed"),
            (QuickPlot::SignalView, "KLK3", "signal-klk3"),
            (QuickPlot::SignalView, "FKBP5", "signal-fkbp5"),
        ];
        for (at, (plot, name, stem)) in figures.iter().enumerate() {
            step.requests
                .push(signal(*plot, name, 50_840_000 + at as u32));
            step.figures.push(GuidedFigure {
                file: format!("results/figures/find-changed-regions-{stem}-r1881-vs-vehicle.png"),
                label: if *plot == QuickPlot::SignalTop {
                    sandhill_proto::SIGNAL_TOP_LABEL.into()
                } else {
                    sandhill_proto::signal_label(name)
                },
                plot: Some(*plot),
                table: Some(table.clone()),
            });
        }
        let extras = Extras {
            compared: None,
            compared_figure: None,
            exists: &|_| true,
        };
        let deck = deck(&analysis, &extras);
        let titles = deck.slide_titles();
        for title in [
            "Signal at KLK3",
            "Signal at FKBP5",
            "R1881 against Vehicle: the signal at the most changed regions",
        ] {
            assert!(titles.iter().any(|t| t == title), "{title}: {titles:?}");
        }
        let report = guided::report_text_in(&analysis, "2026-12-08", None, None, &|_| true);
        for stem in ["signal-most-changed", "signal-klk3", "signal-fkbp5"] {
            assert!(
                report.contains(&format!(
                    "results/figures/find-changed-regions-{stem}-r1881-vs-vehicle.png"
                )),
                "{stem}"
            );
        }
        let files: HashMap<String, String> = scripts(&analysis, &deck).into_iter().collect();
        let of = |label: &str| {
            let figure = deck.figures.iter().find(|f| f.label == label).unwrap();
            files[figure.script.as_ref().unwrap()].clone()
        };
        let klk3 = of("Signal at KLK3");
        let fkbp5 = of("Signal at FKBP5");
        assert!(klk3.contains("signal_plot(\n"), "{klk3}");
        assert!(klk3.contains("name = \"KLK3\""), "{klk3}");
        assert!(fkbp5.contains("name = \"FKBP5\""), "{fkbp5}");
        assert!(
            klk3.contains("start = 50840001"),
            "each its own stretch: {klk3}"
        );
        assert!(fkbp5.contains("start = 50840002"), "{fkbp5}");
        assert!(klk3.contains("every_sample = FALSE"), "{klk3}");
        assert!(klk3.contains("scale_limit = NULL"), "{klk3}");
        assert!(klk3.contains("group_colours = c(Vehicle = "), "{klk3}");
        assert!(
            klk3.contains(
                "path = \"results/pipeline/bwa/merged_replicate/bigwig/R1881.mRp.clN.bigWig\""
            ),
            "{klk3}"
        );
        let top = of(sandhill_proto::SIGNAL_TOP_LABEL);
        assert!(top.contains("most_changed_signal_plot(\n"), "{top}");
        assert!(top.contains("regions = 6"), "{top}");
        assert!(
            files["scripts/README.txt"].contains("every_sample, scale_limit and bars"),
            "{}",
            files["scripts/README.txt"]
        );
    }

    /// Motifs against the genome (Q903-Q908): its slide says what stands
    /// out, and its script draws it from the saved table, running nothing.
    #[test]
    fn motifs_against_the_genome_gets_its_slide_and_a_script_from_its_table() {
        let mut analysis = atac();
        let file = "results/figures/motifs-genome-motifs_region_counts_deseq2_R1881_vs_Vehicle.png";
        let step = analysis
            .steps
            .iter_mut()
            .find(|step| step.id == GuidedStepId::Motifs)
            .unwrap();
        step.figures.push(GuidedFigure {
            file: file.into(),
            label: "Motifs against the genome".into(),
            plot: None,
            table: None,
        });
        step.facts["comparisons"][0]["genome"] = serde_json::json!({
            "regions": 300, "open_regions": 300, "top": ["FOX", "CTCF", "AR"],
            "rows": ["FOX: 28 factors", "CTCF", "AR, NR3C1, NR3C2 and 1 alike"]
        });
        let deck = deck(
            &analysis,
            &Extras {
                compared: None,
                compared_figure: None,
                exists: &|_| true,
            },
        );
        let genome = deck.figures.iter().find(|f| f.file == file).unwrap();
        assert_eq!(
            genome.title,
            "Across all open regions: FOX, CTCF and AR motifs"
        );
        let heatmap = deck
            .figures
            .iter()
            .find(|f| f.file.contains("motifs-heatmap-"))
            .unwrap();
        assert_eq!(heatmap.title, "Most opened regions: HSF2 and ZBTB12 motifs");
        let script = genome.script.clone().unwrap();
        let written = scripts(&analysis, &deck);
        let (_, text) = written.iter().find(|(name, _)| *name == script).unwrap();
        assert!(text.contains("motifs_genome_plot("), "{text}");
        assert!(text.contains(
            "table = \"results/motifs/motifs_region_counts_deseq2_R1881_vs_Vehicle/motifs_vs_genome.csv\""
        ));
        assert!(text.contains("regions = 300") && text.contains("open_regions = 300"));
        assert!(text.contains("nothing is analysed again"), "{text}");
        // An analysis saved before the check: no facts, the label stays.
        let step = analysis
            .steps
            .iter_mut()
            .find(|step| step.id == GuidedStepId::Motifs)
            .unwrap();
        step.facts["comparisons"][0]
            .as_object_mut()
            .unwrap()
            .remove("genome");
        let deck = super::deck(
            &analysis,
            &Extras {
                compared: None,
                compared_figure: None,
                exists: &|_| true,
            },
        );
        let genome = deck.figures.iter().find(|f| f.file == file).unwrap();
        assert_eq!(genome.title, "No motif stands out against the genome");
    }

    /// The same study as ChIP-seq of the androgen receptor: its slides
    /// and step texts say peaks, gained and lost, never ATAC-seq's open
    /// regions (`docs/design/chip-cut-plan.md`, section 10).
    fn chip() -> GuidedAnalysis {
        let mut analysis = atac();
        analysis.kind = GuidedKind::ChipCut;
        let reads = analysis.reads.as_mut().unwrap();
        reads.atac.as_mut().unwrap().chip = Some(sandhill_proto::ChipChoice {
            method: sandhill_proto::ChipMethod::ChipSeq,
            antibody: "AR".into(),
            target: sandhill_proto::ChipTarget::Factor,
            spike_in: Default::default(),
        });
        let pipeline = reads.pipeline.as_mut().unwrap();
        pipeline.name = "nf-core/chipseq".into();
        let atac = pipeline.atac.as_mut().unwrap();
        for (sample, group, control) in [
            ("R1881_AR_rep1", "R1881", Some("R1881_input_rep1")),
            ("R1881_input_rep1", "", None),
        ] {
            atac.samples.push(sandhill_proto::AtacSample {
                assignment: sandhill_proto::AtacAssignment {
                    sample: sample.into(),
                    group: group.into(),
                    replicate: 1,
                    antibody: control.map(|_| "AR".into()),
                    control: control.map(str::to_owned),
                    control_kind: control
                        .is_none()
                        .then_some(sandhill_proto::ChipControlKind::InputDna),
                },
                pipeline_group: group.into(),
                pipeline_replicate: 1,
            });
        }
        analysis
    }

    const ATAC_WORDS: [&str; 7] = [
        "open region",
        "Open region",
        "opened",
        "Opened",
        " closed",
        "Closed",
        "accessib",
    ];

    #[test]
    fn chipseq_slides_and_step_texts_say_peaks_gained_and_lost() {
        let analysis = chip();
        let deck = deck(
            &analysis,
            &Extras {
                compared: None,
                compared_figure: None,
                exists: &|_| true,
            },
        );
        let titles = deck.slide_titles();
        assert_eq!(
            titles[1..10],
            [
                "100% of the peaks sit at promoters",
                "300 peaks near 40 genes",
                "220 of 300 peaks did not change",
                "R1881 gained 60 peaks and lost 20",
                "The most changed peaks, sample by sample",
                "Most gained peaks: HSF2 and ZBTB12 motifs",
                "80 changed peaks in 5 bins",
                "3 terms for genes near lost peaks",
                "3 terms for genes near lost peaks",
            ]
        );
        for title in &titles {
            for word in ATAC_WORDS {
                assert!(!title.contains(word), "{word:?} in {title:?}");
            }
        }
        let changed = guided::explanation(
            GuidedKind::ChipCut,
            GuidedLanguage::R,
            GuidedStepId::Changed,
        );
        assert!(changed.contains(
            "a whole cloud of peaks lifted above or below zero can be the result itself"
        ));
        for id in GuidedKind::ChipCut.steps() {
            let text = guided::explanation(GuidedKind::ChipCut, GuidedLanguage::R, *id);
            for word in ATAC_WORDS {
                assert!(!text.contains(word), "{word:?} in {id:?}: {text}");
            }
        }
    }

    /// The same study as CUT&RUN without IgG, as GSE283232's androgen
    /// receptor (phase 4): nf-core/cutandrun, Bowtie2, SEACR's strongest
    /// 5%, Sandhill's count, and the method's own Read quality.
    fn cut_and_run() -> GuidedAnalysis {
        let mut analysis = chip();
        let reads = analysis.reads.as_mut().unwrap();
        if let Some(chip) = reads.atac.as_mut().unwrap().chip.as_mut() {
            chip.method = sandhill_proto::ChipMethod::CutRun;
        }
        let pipeline = reads.pipeline.as_mut().unwrap();
        pipeline.name = "nf-core/cutandrun".into();
        pipeline.release = "3.3.0dev".into();
        let atac = pipeline.atac.as_mut().unwrap();
        atac.bwa_version = "2.4.4".into();
        atac.samples
            .retain(|sample| !sample.assignment.is_control());
        for sample in &mut atac.samples {
            sample.assignment.control = None;
        }
        analysis
    }

    /// Nothing changed (Q1232): the report says Pathways was skipped where
    /// the step would be; with 10 or more changed, or Pathways run, it
    /// doesn't.
    #[test]
    fn a_skipped_pathways_is_said_in_the_report() {
        let with = |up: u64| {
            let mut analysis = cut_and_run();
            for step in &mut analysis.steps {
                if step.id == GuidedStepId::Changed {
                    step.status = sandhill_proto::GuidedStatus::Done;
                    step.facts = serde_json::json!({"comparisons": [
                        {"table": "changed", "counts": {"tested": 449_615, "up": up, "down": 0}}
                    ]});
                }
                if step.id == GuidedStepId::Pathways {
                    step.status = sandhill_proto::GuidedStatus::NotRun;
                }
            }
            analysis
        };
        let report = guided::report_text_in(&with(0), "2026-12-10", None, None, &|_| true);
        assert!(
            report.contains("## Pathways\n\nSkipped: fewer than 10 regions passed Find changed regions' cutoffs, so no pathways were tested."),
            "{report}"
        );
        let report = guided::report_text_in(&with(10), "2026-12-10", None, None, &|_| true);
        assert!(!report.contains("Skipped: fewer than 10"), "{report}");
        // Motifs compared only with the genome: its own explanation.
        let mut genome_only = with(0);
        for step in &mut genome_only.steps {
            if step.id == GuidedStepId::Motifs {
                step.facts = serde_json::json!({"comparisons": [{"genome_only": true}]});
            }
        }
        let said = guided::explanation_for(&genome_only, GuidedStepId::Motifs);
        assert!(said.contains("weren't tested in bins") && !said.contains("split into bins"));
        assert!(
            guided::explanation_for(&with(0), GuidedStepId::Motifs).contains("split into bins")
        );
    }

    /// CUT&RUN against Input DNA (Q1229, Q1235): the methods say MACS2's
    /// narrow peaks against each sample's Input DNA, its duplicates removed
    /// from the Input DNA only and not counted; the explanations say Input
    /// DNA, not IgG.
    #[test]
    fn cut_and_run_against_input_dna_says_macs2() {
        let mut analysis = chip();
        let reads = analysis.reads.as_mut().unwrap();
        let atac_reads = reads.atac.as_mut().unwrap();
        if let Some(chip) = atac_reads.chip.as_mut() {
            chip.method = sandhill_proto::ChipMethod::CutRun;
        }
        let pipeline = reads.pipeline.as_mut().unwrap();
        pipeline.name = "nf-core/cutandrun".into();
        pipeline.release = "3.3.0dev".into();
        let run = pipeline.atac.as_mut().unwrap();
        run.bwa_version = "2.4.4".into();
        assert!(
            run.samples
                .iter()
                .any(|s| s.assignment.control_kind
                    == Some(sandhill_proto::ChipControlKind::InputDna))
        );
        let assignments: Vec<_> = run.samples.iter().map(|s| s.assignment.clone()).collect();
        reads.atac.as_mut().unwrap().assignments = assignments;
        let done = guided::completed_steps(&analysis);
        let text = crate::quick::reads::summary::methods(&analysis, &done).unwrap();
        for said in [
            "MACS2 2.2.7.1 found each sample's narrow peaks against its Input DNA",
            "q below 0.01, duplicates kept, nf-core's settings",
            "duplicates were marked with Picard and removed from the Input DNA only",
            "; the Input DNA was not counted",
        ] {
            assert!(text.contains(said), "{said:?} in {text}");
        }
        for never in ["SEACR", "IgG"] {
            assert!(!text.contains(never), "{never:?} in {text}");
        }
        for id in [GuidedStepId::Samples, GuidedStepId::ReadQuality] {
            let said = guided::explanation_for(&analysis, id);
            assert!(
                said.contains("Input DNA") && !said.contains("IgG"),
                "{id:?}: {said}"
            );
        }
    }

    #[test]
    fn cut_and_runs_report_says_its_own_tools_and_numbers() {
        let mut analysis = cut_and_run();
        for step in &mut analysis.steps {
            if step.id == GuidedStepId::ReadQuality {
                step.facts = serde_json::to_value(sandhill_proto::AtacQuality {
                    samples: vec![sandhill_proto::AtacQualitySample {
                        sample: "R1881_AR_rep1".into(),
                        usable_fragments: Some(14_200_000),
                        frip: Some(0.212),
                        under_120: Some(0.31),
                        paired: true,
                        ..Default::default()
                    }],
                    sentence: String::new(),
                    checks: Vec::new(),
                    advisories: Vec::new(),
                    notes: Vec::new(),
                    table: String::new(),
                    multiqc_report: None,
                    ataqv_report: None,
                    encode_tss: false,
                    figures: Vec::new(),
                    figure_notes: Vec::new(),
                })
                .unwrap();
            }
        }
        let done = guided::completed_steps(&analysis);
        let text = crate::quick::reads::summary::methods(&analysis, &done).unwrap();
        for said in [
            "CUT&RUN peaks of AR (transcription factor) were found with nf-core/cutandrun 3.3.0dev",
            "leaving out its deepTools heat maps",
            "aligned with Bowtie2 2.4.4",
            "the CUT&RUN suspect list (Nordin and others, 2023)",
            "SEACR 1.3 kept each sample's strongest 5% of signal as its peaks, with no IgG",
            "duplicates were marked with Picard and kept,",
            "scaled by its own size, per million fragments",
            "Sandhill counted each sample's fragments with featureCounts (subread 2.1.1",
            "14.2 million usable fragments, 21.2% of fragments in peaks, 31.0% of fragments under 120 bases",
        ] {
            assert!(text.contains(said), "{said:?} in {text}");
        }
        for never in [
            "MACS3",
            "BWA",
            "phantompeakqualtools",
            "NSC",
            "ENCODE's",
            "IgG were not counted",
        ] {
            assert!(!text.contains(never), "{never:?} in {text}");
        }
        // The steps' texts: fragments and SEACR, not ChIP-seq's tools.
        for id in GuidedKind::ChipCut.steps() {
            let said = guided::explanation_for(&analysis, *id);
            for never in ["NSC", "phantompeak", "ENCODE's ChIP-seq", "usable reads"] {
                assert!(!said.contains(never), "{never:?} in {id:?}: {said}");
            }
        }
        assert!(
            guided::explanation_for(&analysis, GuidedStepId::Samples)
                .contains("with no IgG, SEACR kept each sample's strongest 5%")
        );
        assert!(
            guided::explanation_for(&analysis, GuidedStepId::Changed)
                .contains("a change across the whole genome, a mark lost everywhere after a drug, doesn't show")
        );
        // No IgG: Read quality speaks of the samples only.
        let quality = guided::explanation_for(&analysis, GuidedStepId::ReadQuality);
        assert!(quality.contains("describe each sample's library") && !quality.contains("IgG"));
        // With E. coli DNA named: the spike-in, and the way to the others.
        let mut spiked = analysis.clone();
        if let Some(chip) = spiked
            .reads
            .as_mut()
            .and_then(|reads| reads.atac.as_mut())
            .and_then(|atac| atac.chip.as_mut())
        {
            chip.spike_in = sandhill_proto::ChipSpikeIn::EColi;
        }
        assert!(
            guided::explanation_for(&spiked, GuidedStepId::Changed)
                .contains("normalised by each sample's E. coli spike-in read pairs")
        );
    }

    #[test]
    fn chipseqs_methods_name_the_method_controls_problem_regions_and_own_size() {
        let mut analysis = chip();
        for step in &mut analysis.steps {
            if step.id == GuidedStepId::ReadQuality {
                step.facts = serde_json::to_value(sandhill_proto::AtacQuality {
                    samples: vec![
                        sandhill_proto::AtacQualitySample {
                            sample: "R1881_AR_rep1".into(),
                            usable_fragments: Some(52_300_000),
                            frip: Some(0.081),
                            nsc: Some(1.21),
                            rsc: Some(1.84),
                            ..Default::default()
                        },
                        sandhill_proto::AtacQualitySample {
                            sample: "R1881_input_rep1".into(),
                            control: Some(sandhill_proto::ChipControlKind::InputDna),
                            usable_fragments: Some(40_000_000),
                            nsc: Some(1.01),
                            rsc: Some(0.4),
                            ..Default::default()
                        },
                    ],
                    sentence: String::new(),
                    checks: Vec::new(),
                    advisories: Vec::new(),
                    notes: Vec::new(),
                    table: String::new(),
                    multiqc_report: None,
                    ataqv_report: None,
                    encode_tss: false,
                    figures: Vec::new(),
                    figure_notes: Vec::new(),
                })
                .unwrap();
            }
        }
        let done = guided::completed_steps(&analysis);
        let text = crate::quick::reads::summary::methods(&analysis, &done).unwrap();
        for said in [
            "ChIP-seq peaks of AR (transcription factor) were found with nf-core/chipseq",
            "leaving out deepTools' profile figures",
            "MACS3 found each sample's narrow peaks against its control (R1881_AR_rep1 against R1881_input_rep1)",
            "the controls were not counted",
            "compared by their own size (usable reads), with no spike-in",
            "phantompeakqualtools",
            "52.3 million usable reads, 8.1% of reads in peaks, NSC 1.21, RSC 1.84",
        ] {
            assert!(text.contains(said), "{said:?} in {text}");
        }
        assert!(
            !text.contains("40.0 million"),
            "the control's numbers stay out: {text}"
        );
        // Read pairs are counted as fragments, as Read quality says them.
        for step in &mut analysis.steps {
            if step.id == GuidedStepId::ReadQuality {
                step.facts["samples"][0]["paired"] = serde_json::Value::Bool(true);
            }
        }
        let done = guided::completed_steps(&analysis);
        let paired = crate::quick::reads::summary::methods(&analysis, &done).unwrap();
        assert!(
            paired.contains("own size (usable fragments)")
                && paired.contains("52.3 million usable fragments"),
            "{paired}"
        );
    }

    #[test]
    fn the_slides_put_results_first_then_quality_methods_and_references() {
        let analysis = atac();
        let deck = deck(
            &analysis,
            &Extras {
                compared: None,
                compared_figure: None,
                exists: &|_| true,
            },
        );
        let titles = deck.slide_titles();
        assert_eq!(titles[0], "Made-up LNCaP-style study");
        assert_eq!(
            titles[1..11],
            [
                "100% of the regions sit at promoters",
                "300 regions near 40 genes",
                "220 of 300 regions did not change",
                "R1881 opened 60 regions and closed 20",
                "The most changed regions, sample by sample",
                "Most opened regions: HSF2 and ZBTB12 motifs",
                "80 changed regions in 5 bins",
                "3 terms for genes near closed regions",
                "3 terms for genes near closed regions",
                "Quality",
            ]
        );
        let methods = titles
            .iter()
            .position(|t| t.starts_with("Methods"))
            .unwrap();
        assert!(
            titles[11..methods]
                .iter()
                .all(|t| !t.starts_with("Methods"))
        );
        assert_eq!(titles.last().unwrap(), "References");
        assert_eq!(
            deck.figures.iter().map(|f| f.number).collect::<Vec<_>>(),
            [2, 3, 4, 5, 6, 7, 8, 9, 10, 12, 13, 14, 15],
            "the Quality slide is 11"
        );
        assert!(
            deck.figures[3]
                .caption
                .ends_with("scripts/05-volcano-r1881-vs-vehicle.R")
        );
        assert!(
            deck.subtitle.contains("Vehicle (3) and R1881 (3)"),
            "{}",
            deck.subtitle
        );
        let slides = slides_text(&deck, "2026-12-06");
        assert!(slides.contains("date: \"6 December 2026\""));
        assert!(slides.contains("# Quality\n\n## Library sizes"));
        assert!(!slides.contains("```{"), "the slides run nothing");
    }

    #[test]
    fn scripts_call_drawing_functions_by_name_and_run_again_elsewhere() {
        let analysis = atac();
        let deck = deck(
            &analysis,
            &Extras {
                compared: None,
                compared_figure: None,
                exists: &|_| true,
            },
        );
        let files: HashMap<String, String> = scripts(&analysis, &deck).into_iter().collect();
        let volcano = &files["scripts/05-volcano-r1881-vs-vehicle.R"];
        assert!(
            volcano.contains("source(\"scripts/sandhill-figures.R\")"),
            "{volcano}"
        );
        assert!(volcano.contains(
            "volcano_plot(\n  table = \"results/region_counts_deseq2_R1881_vs_Vehicle.csv\","
        ));
        assert!(volcano.contains("  ids = \"region_id\",\n  fold_change = \"log2FoldChange\","));
        assert!(volcano.contains("file = \"results/redrawn/05-volcano-r1881-vs-vehicle.png\""));
        assert!(volcano.contains("(Find changed regions)"), "{volcano}");
        let nearby = &files["scripts/02-where-the-regions-fall.R"];
        assert!(nearby.contains("nearby_genes("), "{nearby}");
        let whole = &files["scripts/00-whole-analysis.R"];
        assert!(whole.contains("\"directory\":\"results-again\""), "{whole}");
        assert!(
            whole.contains("\"file\":\"results/peaks/region_counts.tsv\""),
            "inputs stay"
        );
        assert!(
            !whole.contains("\"file\":\"results/region_counts_deseq2"),
            "{whole}"
        );
        assert!(files["scripts/README.txt"].contains("05-volcano-r1881-vs-vehicle.R  slide 5"));
        assert!(files.contains_key("scripts/sandhill-figures.R"));
    }

    /// Q1363: a Quality check PCA kept coloured by one factor and shaped
    /// by another: its script names both, and the samples' levels of each
    /// as `groups` and `shapes`.
    #[test]
    fn a_pcas_colour_and_shape_by_are_written_in_its_script() {
        let settings = QuickSettings {
            samples: vec!["S1".into(), "S2".into()],
            values: Some(sandhill_proto::QuickValues::Counts),
            groups: vec![("S1".into(), "day 1".into()), ("S2".into(), "day 2".into())],
            group_levels: vec!["day 1".into(), "day 2".into()],
            group_name: Some("batch".into()),
            shapes: vec![
                ("S1".into(), "untreated".into()),
                ("S2".into(), "dex".into()),
            ],
            shape_levels: vec!["untreated".into(), "dex".into()],
            shape_name: Some("treatment".into()),
            figure: Some(QuickFigure {
                colour_by: Some("batch".into()),
                shape_by: Some("treatment".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        let request = QuickRequest::Plot {
            plot: QuickPlot::Pca,
            table: "counts".into(),
            settings: Box::new(settings),
            output: None,
        };
        let figure = DeckFigure {
            number: 3,
            step: GuidedStepId::Quality,
            file: "results/figures/quality-check-pca.png".into(),
            label: "PCA".into(),
            comparison: None,
            title: "PCA".into(),
            caption: String::new(),
            script: Some("scripts/03-pca.R".into()),
            notes: "",
            quality: true,
        };
        let step = GuidedStep::new(GuidedStepId::Quality);
        let files = HashMap::from([("counts".to_string(), "data/counts.tsv".to_string())]);
        let script = figure_script(
            GuidedKind::BulkRnaseq,
            &figure,
            &step,
            &request,
            &files,
            &HashSet::new(),
        )
        .expect("a PCA script");
        assert!(script.contains("pca_plot("), "{script}");
        assert!(
            script.contains("groups = c(\"S1\" = \"day 1\", \"S2\" = \"day 2\")"),
            "{script}"
        );
        assert!(
            script.contains("shapes = c(\"S1\" = \"untreated\", \"S2\" = \"dex\")"),
            "{script}"
        );
        assert!(
            script.contains("shape_order = list(\"untreated\", \"dex\")"),
            "{script}"
        );
        assert!(script.contains("shape_name = \"treatment\""), "{script}");
        assert!(script.contains("colour_by = \"batch\","), "{script}");
        assert!(script.contains("shape_by = \"treatment\","), "{script}");
    }

    #[test]
    fn a_figures_options_are_written_by_name_sandhills_included() {
        let analysis = atac();
        let deck = deck(
            &analysis,
            &Extras {
                compared: None,
                compared_figure: None,
                exists: &|_| true,
            },
        );
        let files: HashMap<String, String> = scripts(&analysis, &deck).into_iter().collect();
        let volcano = &files["scripts/05-volcano-r1881-vs-vehicle.R"];
        let look = volcano
            .split("  # How it looks (Options… in the Guide). Change these and run again.\n")
            .nth(1)
            .unwrap_or_else(|| panic!("{volcano}"));
        assert!(look.starts_with(
            "  colours = c(higher = \"#D55E00\", higher_light = \"#E8A673\", lower = \"#0072B2\",\n              lower_light = \"#73B1D5\", unchanged = \"grey70\"),\n"
        ), "{look}");
        let noted = |line: &str, note: &str| format!("{line:<44}# {note}\n");
        for line in [
            noted("  labelled = 5,", "regions labelled on each side"),
            noted(
                "  label_genes = c(\"KLK3\", \"TMPRSS2\"),",
                "also labelled, by name",
            ),
            noted("  text_size = 16,", "points"),
            noted(
                "  dots = \"by average\",",
                "or \"small\", \"medium\", \"large\"",
            ),
            noted(
                "  fold_change_limit = 4,",
                "NULL: automatic, the same both sides",
            ),
            noted("  significance_limit = NULL,", "NULL: automatic"),
            "  group_titles = c(\"R1881\", \"Vehicle\"),\n".to_string(),
            noted("  title = NULL,", "NULL: no title"),
        ] {
            assert!(look.contains(&line), "{line}\n{look}");
        }
        assert!(
            look.ends_with("  file = \"results/redrawn/05-volcano-r1881-vs-vehicle.png\"\n)\n")
        );
        assert!(!volcano.contains("figure = list("), "{volcano}");
        // A figure with no options of its own: Sandhill's, written all the same.
        let ma = files
            .iter()
            .find(|(name, _)| name.contains("-ma-"))
            .map(|(_, text)| text)
            .unwrap();
        assert!(ma.contains("  colours = c(higher = \"#E41A1C\""), "{ma}");
        // The PCA's groups each with their colour, by name, as drawn.
        let pca = files
            .iter()
            .find(|(name, _)| name.contains("pca"))
            .unwrap()
            .1;
        assert!(
            pca.contains("  group_colours = c(Vehicle = \"#E64B35\", R1881 = \"#4DBBD5\"),\n"),
            "{pca}"
        );
        assert!(pca.contains("  sample_names = TRUE,\n"), "{pca}");
        // A pathway dot plot's: terms, where names wrap, its panels' titles.
        let dot = files
            .iter()
            .find(|(name, text)| name.ends_with(".R") && text.contains("pathway_dot_plot("))
            .unwrap()
            .1;
        assert!(dot.contains("  terms = 10,"), "{dot}");
        assert!(dot.contains("  wrap = 40,"), "{dot}");
        assert!(dot.contains("  panel_titles = NULL,"), "{dot}");
        // Figures without options have no such lines.
        let nearby = &files["scripts/02-where-the-regions-fall.R"];
        assert!(!nearby.contains("How it looks"), "{nearby}");
    }

    /// The R for figure tests: `SANDHILL_TEST_RSCRIPT`, else Homebrew's.
    fn test_rscript() -> Option<std::path::PathBuf> {
        std::env::var_os("SANDHILL_TEST_RSCRIPT")
            .map_or_else(
                || std::path::PathBuf::from("/opt/homebrew/bin/Rscript"),
                std::path::PathBuf::from,
            )
            .canonicalize()
            .ok()
            .filter(|path| path.is_file())
    }

    #[test]
    fn ma_label_options_reach_the_script_and_methods() {
        let mut analysis = atac();
        let changed = analysis
            .steps
            .iter_mut()
            .find(|step| step.id == GuidedStepId::Changed)
            .unwrap();
        let request = changed
            .requests
            .iter_mut()
            .find(|request| {
                matches!(
                    request,
                    QuickRequest::Plot {
                        plot: QuickPlot::Ma,
                        ..
                    }
                )
            })
            .unwrap();
        let QuickRequest::Plot { settings, .. } = request else {
            unreachable!()
        };
        settings.regions = false;
        settings.label_beyond_threshold = Some(true);
        settings.figure = Some(sandhill_proto::QuickFigure {
            labelled: Some(15),
            label_genes: vec!["COL1A1".into()],
            ..Default::default()
        });
        let deck = deck(
            &analysis,
            &Extras {
                compared: None,
                compared_figure: None,
                exists: &|_| true,
            },
        );
        let script = scripts(&analysis, &deck)
            .into_iter()
            .find(|(_, text)| text.contains("\nma_plot("))
            .unwrap()
            .1;
        for part in [
            "labelled = 15,",
            "label_beyond_threshold = TRUE,",
            "label_genes = c(\"COL1A1\"),",
        ] {
            assert!(script.contains(part), "{script}");
        }
        assert!(methods_text(&deck).contains("Automatic labels in the MA plots"));
    }

    #[test]
    fn scripts_keep_the_off_state_for_both_gene_plots() {
        for plot in [QuickPlot::Volcano, QuickPlot::Ma] {
            let settings = QuickSettings {
                gene: Some("gene".into()),
                label_beyond_threshold: Some(false),
                ..Default::default()
            };
            let args = look_args(plot, &settings);
            assert!(
                args.iter()
                    .any(|(name, value, _)| name == "label_beyond_threshold" && value == "FALSE")
            );
            assert!(args.iter().any(|(name, value, note)| name == "labelled"
                && value == "10"
                && note.starts_with("significant genes")));
        }
    }

    #[test]
    fn ma_labels_rank_both_sides_and_keep_named_genes() {
        let Some(rscript) = test_rscript() else {
            eprintln!("skipping MA labels: R is needed");
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("quick.R"), super::super::run::SCRIPT).unwrap();
        let test = r#"
if (!all(vapply(c("ggplot2", "ggrepel", "PubOmixR"), requireNamespace, logical(1), quietly = TRUE))) {
  cat("MISSING\n")
  quit(status = 0)
}
if (utils::packageVersion("PubOmixR") < "0.3.7") {
  cat("MISSING\n")
  quit(status = 0)
}
source("quick.R")
tab <- data.frame(symbol = c("LRRC8A", "COL1A1", "EDGE", "DUSP1", "KLF15",
                             "CRISPLD2", "FKBP5", "ZBTB16", "CITED2", "GADD45B"),
                  fc = c(.5, -.5, 1, 3, 2, 4, -3, -2, 2.5, -.2),
                  padj = c(.0001, .0002, .0003, .01, .001, .02, .005, .03, .05, .2),
                  average = seq(100, 1000, by = 100))
draw <- function(options, beyond = TRUE, cutoffs = list(padj = .05, lfc = 1)) {
  request <- list(gene = "symbol", fc = "fc", padj = "padj", mean = "average",
                  label_beyond_threshold = beyond, figure = options, cutoffs = cutoffs)
  p <- NULL
  outcome <- environment(sandhill_quick)$de_plots("ma", tab, request, NULL, function(plot) p <<- plot)
  layers <- Filter(function(layer) inherits(layer$geom, "GeomTextRepel"), p$layers)
  stopifnot(length(layers) == 1L, identical(outcome$facts$labels, I(layers[[1L]]$data$gene)))
  built <- ggplot2::ggplot_build(p)
  stopifnot(identical(built$data[[2L]]$yintercept, unique(c(-cutoffs$lfc, 0, cutoffs$lfc))))
  env <- environment(sandhill_quick)
  env$de_plots("top_genes", tab, request, "cutoff_test_genes", function(...) stop("unexpected draw"))
  stopifnot(outcome$facts$up + outcome$facts$down == nrow(cutoff_test_genes))
  stopifnot(setequal(p$data$gene[p$data$change %in% c("up", "down")], cutoff_test_genes$symbol))
  layers[[1L]]$data$gene
}
stopifnot(setequal(draw(NULL), c("DUSP1", "KLF15", "CRISPLD2", "FKBP5", "ZBTB16")))
stopifnot(setequal(draw(list(labelled = 1L, label_genes = c("col1a1", "GADD45B"))),
                   c("KLF15", "FKBP5", "COL1A1", "GADD45B")))
stopifnot(setequal(draw(list(labelled = 1L), FALSE), c("LRRC8A", "COL1A1")))
stopifnot(setequal(draw(NULL, cutoffs = list(padj = .009, lfc = 1.5)), c("KLF15", "FKBP5")))
environment(sandhill_quick)$de_plots(
  "top_genes", tab, list(gene = "symbol", fc = "fc", padj = "padj",
                        cutoffs = list(padj = .00001, lfc = 5)),
  "cutoff_test_genes", function(...) stop("unexpected draw"))
stopifnot(nrow(cutoff_test_genes) == 0L)
cat("LABELS PASSED\n")
"#;
        std::fs::write(dir.path().join("test.R"), test).unwrap();
        let out = std::process::Command::new(rscript)
            .args(["--vanilla", "test.R"])
            .current_dir(dir.path())
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        if stdout.contains("MISSING") {
            eprintln!("skipping MA labels: ggplot2, ggrepel and PubOmixR 0.3.7 are needed");
            return;
        }
        assert!(stdout.contains("LABELS PASSED"), "{stdout}");
    }

    #[test]
    fn apeglm_fallback_keeps_deseq2_results_and_explains_the_comparison() {
        let Some(rscript) = test_rscript() else {
            eprintln!("skipping apeglm fallback: R is needed");
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("quick.R"), super::super::run::SCRIPT).unwrap();
        let test = r#"
if (!all(vapply(c("DESeq2", "apeglm"), requireNamespace, logical(1), quietly = TRUE))) {
  cat("MISSING\n")
  quit(status = 0)
}
source("quick.R")
set.seed(26)
samples <- paste0("sample", 1:8)
groups <- rep(c("control", "dex"), each = 4L)
genes <- paste0("ENSG", sprintf("%011d", 1:300))
mu <- rep(seq(30, 500, length.out = length(genes)), each = 8L)
counts <- matrix(rnbinom(length(mu), mu = mu, size = 4), ncol = 8L, byrow = TRUE,
                 dimnames = list(NULL, samples))
tab <- data.frame(gene = genes, counts)
request <- list(action = "differential", table = "tab",
  settings = list(method = "deseq2", gene = "gene", samples = samples,
    design = list(formula = "~ condition", factors = list(list(
      name = "condition", levels = c("control", "dex"),
      assignments = unname(Map(c, samples, groups))
    ))), batch = list(mode = "none"), cutoffs = list(padj = .05, lfc = 1),
    outputs = list(list(name = "compared", comparison = list(higher = "dex", lower = "control"),
      contrast = list(kind = "levels", factor = "condition", higher = "dex", lower = "control"))),
    normalized = "norm", directory = "results", shrink = FALSE))
plain <- sandhill_quick(request)
unshrunk <- compared
stopifnot(is.null(plain$facts$shrink_note))
request$settings$shrink <- TRUE
assign("de_shrink", function(...) stop("test fit failure"), envir = environment(sandhill_quick))
fallback <- sandhill_quick(request)
stopifnot(identical(compared, unshrunk),
          grepl("apeglm could not shrink fold changes for dex vs control", fallback$facts$shrink_note, fixed = TRUE),
          grepl("shown unshrunk", fallback$facts$methods, fixed = TRUE),
          !grepl("were shrunk with apeglm", fallback$facts$methods, fixed = TRUE))
cat("FALLBACK PASSED\n")
"#;
        std::fs::write(dir.path().join("test.R"), test).unwrap();
        let out = std::process::Command::new(rscript)
            .args(["--vanilla", "test.R"])
            .current_dir(dir.path())
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        if stdout.contains("MISSING") {
            eprintln!("skipping apeglm fallback: DESeq2 and apeglm are needed");
            return;
        }
        assert!(stdout.contains("FALLBACK PASSED"), "{stdout}");
    }

    #[test]
    fn only_named_genes_changes_plots_and_replays_without_filtering_the_table() {
        let Some(rscript) = test_rscript() else {
            eprintln!("skipping named genes: R is needed");
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join(".sandhill")).unwrap();
        std::fs::create_dir(dir.path().join("scripts")).unwrap();
        std::fs::write(
            dir.path().join(".sandhill/quick.R"),
            super::super::run::SCRIPT,
        )
        .unwrap();
        std::fs::write(dir.path().join("scripts/sandhill-figures.R"), FIGURES_R).unwrap();
        let test = r#"
needed <- c("ggplot2", "ggrepel", "pheatmap", "PubOmixR")
if (!all(vapply(needed, requireNamespace, logical(1), quietly = TRUE)) ||
    utils::packageVersion("PubOmixR") < "0.3.7") {
  cat("MISSING\n")
  quit(status = 0)
}
source(".sandhill/quick.R")
env <- environment(sandhill_quick)
ids <- c(paste0("ENSG00000000", 101:110, ".2"))
symbols <- c("", NA_character_, ids[3], env$gene_id_without_version(ids[4]), "DUSP1", "FKBP5",
             "KLF15", "VCAM1", "MAOA", "SOX4")
tab <- data.frame(gene_id = ids, gene_name = symbols,
                  fc = rep(c(2.5, -2.5), each = 1, length.out = 10),
                  padj = seq_len(10) / 1000, average = seq_len(10) * 100,
                  S1 = 30:39, S2 = 65:74, S3 = 5:14, S4 = 94:85)
utils::write.csv(tab, "human.csv", row.names = FALSE)
loaded <- env$load_table(list(file = "human.csv", name = "human"))
stopifnot(identical(human$gene_id, ids), identical(human$gene_name[1:4], env$gene_id_without_version(ids[1:4])))
without_names <- env$normalise_gene_names(tab[setdiff(names(tab), "gene_name")])
stopifnot(identical(without_names$gene_id, ids), identical(without_names$gene_name, env$gene_id_without_version(ids)))
info <- env$gene_label_info(tab, list(gene = "gene_id", label = "gene_name"), seq_len(nrow(tab)))
stopifnot(identical(which(info$named), 5:10))

settings <- list(gene = "gene_id", label = "gene_name", fc = "fc", padj = "padj", mean = "average",
                 label_beyond_threshold = TRUE, samples = paste0("S", 1:4), values = "logged",
                 cutoffs = list(padj = .05, lfc = 1),
                 figure = list(labelled = 2, genes_shown = 2))
stopifnot(env$only_named_genes(settings))
grDevices::pdf(NULL)
draw <- function(plot, opts = settings) {
  picture <- NULL
  outcome <- env$de_plots(plot, tab, opts, NULL, function(p, ...) picture <<- p)
  if (plot == "results_heatmap") {
    row_labels <- picture$grobs[[which(picture$layout$name == "row_names")]]$label
    return(list(labels = row_labels, facts = outcome$facts))
  }
  built <- ggplot2::ggplot_build(picture)
  labels <- unlist(lapply(seq_along(picture$layers), function(i) {
    if (inherits(picture$layers[[i]]$geom, "GeomTextRepel")) built$data[[i]]$label
  }))
  list(labels = labels, facts = outcome$facts, n = nrow(picture$data))
}
off <- settings
off$figure$only_named_genes <- FALSE
on_names <- symbols[c(5, 7, 6, 8)]
off_names <- env$gene_id_without_version(ids[c(1, 3, 2, 4)])
for (plot in c("results_heatmap", "volcano", "ma")) {
  on <- draw(plot)
  old <- draw(plot, off)
  stopifnot(setequal(on$labels, on_names), setequal(old$labels, off_names))
  if (plot != "results_heatmap") {
    stopifnot(on$n == 10, old$n == 10, on$facts$up + on$facts$down == 10)
    named_id <- settings
    named_id$figure$label_genes <- ids[1]
    stopifnot(identical(as.character(draw(plot, named_id)$facts$unnamed), ids[1]))
  }
}
env$de_plots("top_genes", tab, settings, "passed", function(...) stop("unexpected figure"))
stopifnot(nrow(passed) == nrow(tab), identical(passed$gene_id, ids),
          identical(passed$gene_name[1:4], env$gene_id_without_version(ids[1:4])))

source("scripts/sandhill-figures.R")
# Replaying the named settings uses the saved switch, including FALSE.
file <- do.call(changed_heatmap, list(table = "human.csv", ids = "gene_id", labels = "gene_name",
                                     fold_change = "fc", adjusted_p = "padj", samples = settings$samples,
                                     values = "logged", genes_shown = 2, only_named_genes = FALSE,
                                     file = "heatmap.png"))
stopifnot(file.exists(file), identical(sandhill_settings(list(only_named_genes = FALSE))$figure$only_named_genes, FALSE))
cat("PASSED\n")
"#;
        std::fs::write(dir.path().join("test.R"), test).unwrap();
        let out = std::process::Command::new(rscript)
            .args(["--vanilla", "test.R"])
            .current_dir(dir.path())
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout);
        if stdout.contains("MISSING") {
            eprintln!(
                "skipping named genes: pheatmap, ggplot2, ggrepel and PubOmixR 0.3.7 are needed"
            );
            return;
        }
        assert!(
            out.status.success() && stdout.contains("PASSED"),
            "{stdout}\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    #[test]
    fn a_kept_figures_script_draws_the_same_picture_in_r() {
        let Some(rscript) = test_rscript() else {
            eprintln!(
                "skipping a kept figure's script: R is needed (SANDHILL_TEST_RSCRIPT or /opt/homebrew/bin/Rscript)"
            );
            return;
        };
        let analysis = atac();
        let deck = deck(
            &analysis,
            &Extras {
                compared: None,
                compared_figure: None,
                exists: &|_| true,
            },
        );
        let files: HashMap<String, String> = scripts(&analysis, &deck).into_iter().collect();
        let dir = tempfile::tempdir().unwrap();
        let at = dir.path();
        for folder in ["scripts", "results", ".sandhill"] {
            std::fs::create_dir_all(at.join(folder)).unwrap();
        }
        std::fs::write(at.join(".sandhill/quick.R"), super::super::run::SCRIPT).unwrap();
        for name in [
            "scripts/sandhill-figures.R",
            "scripts/05-volcano-r1881-vs-vehicle.R",
        ] {
            std::fs::write(at.join(name), &files[name]).unwrap();
        }
        let request = analysis
            .steps
            .iter()
            .flat_map(|step| &step.requests)
            .find(|r| {
                matches!(
                    r,
                    QuickRequest::Plot {
                        plot: QuickPlot::Volcano,
                        ..
                    }
                )
            })
            .unwrap();
        std::fs::write(
            at.join("request.json"),
            serde_json::to_string(request).unwrap(),
        )
        .unwrap();
        // Made-up human regions near prostate genes, and their samples' values.
        let test = r#"
needed <- c("jsonlite", "ggplot2", "ggrepel", "PubOmixR")
missing <- Filter(function(p) !requireNamespace(p, quietly = TRUE), needed)
if (length(missing)) { cat("MISSING", missing, "\n"); quit(status = 0) }
set.seed(3)
n <- 300L
genes <- c("KLK3", "TMPRSS2", "FKBP5", "NKX3-1", "KLK2", "AR", sprintf("LNC%03d", 7:n))
fc <- c(3, 0.1, stats::rnorm(n - 2L, 0, 1.6))
padj <- c(1e-9, 0.7, 10^-stats::runif(n - 2L, 0, 8))
utils::write.csv(data.frame(region_id = sprintf("chr21:%d-%d", 1:n * 1000, 1:n * 1000 + 400),
                            nearest_gene = genes, baseMean = round(exp(stats::runif(n, 3, 8))),
                            log2FoldChange = fc, padj = padj),
                 "results/region_counts_deseq2_R1881_vs_Vehicle.csv", row.names = FALSE)
samples <- c("Vehicle_1", "Vehicle_2", "Vehicle_3", "R1881_1", "R1881_2", "R1881_3")
values <- matrix(stats::rnorm(n * 6L, 8), n, dimnames = list(NULL, samples))
utils::write.csv(data.frame(region_id = sprintf("chr21:%d-%d", 1:n * 1000, 1:n * 1000 + 400), values),
                 "results/region_counts_deseq2_normalized.csv", row.names = FALSE)
source("scripts/sandhill-figures.R")
set.seed(1)
source("scripts/05-volcano-r1881-vs-vehicle.R")
# The Guide's own drawing of the recorded request, as Keep saved it.
request <- jsonlite::fromJSON(readLines("request.json"), simplifyVector = FALSE)
request$table <- sandhill_table("results/region_counts_deseq2_R1881_vs_Vehicle.csv")
dir.create("guide")
request$figure_directory <- file.path(getwd(), "guide")
request$figure_prefix <- "kept"
request$figure_name <- "volcano"
request$figure_label <- "Volcano"
request$figure_quiet <- TRUE
set.seed(1)
invisible(sandhill_quick(request))
same <- identical(unname(tools::md5sum("results/redrawn/05-volcano-r1881-vs-vehicle.png")),
                  unname(tools::md5sum("guide/kept-volcano.png")))
stopifnot(same)
cat("SAME\n")
"#;
        std::fs::write(at.join("test.R"), test).unwrap();
        let out = std::process::Command::new(rscript)
            .args(["--vanilla", "test.R"])
            .current_dir(at)
            .env("R_PROFILE_USER", "/dev/null")
            .env("R_ENVIRON_USER", "/dev/null")
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout);
        if let Some(line) = stdout.lines().find(|l| l.starts_with("MISSING")) {
            eprintln!("skipping a kept figure's script: R lacks{}", &line[7..]);
            return;
        }
        assert!(
            out.status.success() && stdout.contains("SAME"),
            "{stdout}\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    #[test]
    fn heatmap_factor_bars_sort_both_axes_and_replay_in_the_saved_script() {
        let Some(rscript) = test_rscript() else {
            eprintln!("skipping heatmap factor bars: R is needed");
            return;
        };
        let samples: Vec<_> = ["S4", "S1", "S6", "S2", "S3", "S5"]
            .into_iter()
            .map(str::to_owned)
            .collect();
        let factor =
            |name: &str, levels: &[&str], assigned: [&str; 6]| sandhill_proto::QuickFactor {
                name: name.into(),
                levels: levels.iter().map(|x| (*x).into()).collect(),
                assignments: (1..=6)
                    .zip(assigned)
                    .map(|(i, level)| (format!("S{i}"), level.into()))
                    .collect(),
            };
        let cell = factor("cell", &["A", "B", "C"], ["A", "A", "B", "B", "C", "C"]);
        let dex = factor(
            "dex",
            &["control", "treated"],
            [
                "control", "treated", "control", "treated", "control", "treated",
            ],
        );
        let mut colours = sandhill_proto::QuickColours::colour_blind();
        colours.factor_palettes.extend([
            ("cell".into(), sandhill_proto::QuickFactorPalette::Set2),
            ("dex".into(), sandhill_proto::QuickFactorPalette::Dark2),
        ]);
        let settings = QuickSettings {
            gene: Some("gene".into()),
            samples: samples.clone(),
            values: Some(sandhill_proto::QuickValues::Counts),
            groups: dex.assignments.clone(),
            group_levels: dex.levels.clone(),
            group_name: Some("dex".into()),
            heatmap_annotations: vec![cell, dex],
            colours: Some(colours),
            figure: Some(QuickFigure {
                heatmap_factors: vec!["cell".into(), "dex".into()],
                ..Default::default()
            }),
            ..Default::default()
        };
        let request = QuickRequest::Plot {
            plot: QuickPlot::Correlation,
            table: "counts".into(),
            settings: Box::new(settings),
            output: None,
        };
        let figure = DeckFigure {
            number: 1,
            step: GuidedStepId::Quality,
            file: "results/figures/quality-check-sample-correlation.png".into(),
            label: "Sample correlation".into(),
            comparison: None,
            title: "Sample correlation".into(),
            caption: String::new(),
            script: Some("scripts/01-correlation.R".into()),
            notes: "",
            quality: true,
        };
        let step = GuidedStep::new(GuidedStepId::Quality);
        let script = figure_script(
            GuidedKind::BulkRnaseq,
            &figure,
            &step,
            &request,
            &HashMap::from([("counts".into(), "counts.csv".into())]),
            &HashSet::new(),
        )
        .unwrap();
        assert!(script.contains("heatmap_factors = c(\"cell\", \"dex\")"));
        assert!(script.contains("colour_scheme = \"colour_blind\""));
        assert!(script.contains("heatmap_annotations = list("));
        assert!(script.contains("factor_palettes = list(cell = \"set2\", dex = \"dark2\")"));
        let dir = tempfile::tempdir().unwrap();
        let at = dir.path();
        for folder in ["scripts", ".sandhill"] {
            std::fs::create_dir_all(at.join(folder)).unwrap();
        }
        std::fs::write(at.join(".sandhill/quick.R"), super::super::run::SCRIPT).unwrap();
        std::fs::write(at.join("scripts/sandhill-figures.R"), FIGURES_R).unwrap();
        std::fs::write(at.join("scripts/01-correlation.R"), &script).unwrap();
        std::fs::write(
            at.join("request.json"),
            serde_json::to_string(&request).unwrap(),
        )
        .unwrap();
        let test = r##"
needed <- c("jsonlite", "pheatmap", "ggsci", "ggplot2", "ggrepel", "viridisLite")
if (!all(vapply(needed, requireNamespace, logical(1), quietly = TRUE))) {
  cat("MISSING\n"); quit(status = 0)
}
set.seed(1369)
m <- matrix(sample(1:1000, 60), 10L, dimnames = list(NULL, paste0("S", 1:6)))
utils::write.csv(data.frame(gene = sprintf("ENSG0000000%04d", 1:10), m), "counts.csv", row.names = FALSE)
source("scripts/sandhill-figures.R")
trace(pheatmap::pheatmap, tracer = quote({
  seen <<- list(rows = rownames(mat), columns = colnames(mat), row_labels = labels_row,
                labels = rev(names(annotation_col)),
                gaps_col = gaps_col, gaps_row = gaps_row, colours = annotation_colors,
                cluster_rows = cluster_rows, cluster_cols = cluster_cols)
}), print = FALSE)
source("scripts/01-correlation.R")
order <- paste0("S", seq_len(6L))
stopifnot(identical(seen$labels, c("cell", "dex")),
          identical(seen$rows, order), identical(seen$row_labels, order), identical(seen$columns, order),
          identical(seen$gaps_col, c(2L, 4L)), identical(seen$gaps_row, seen$gaps_col),
          identical(seen$cluster_cols, FALSE), identical(seen$cluster_rows, FALSE),
          identical(unname(seen$colours$cell), c("#66C2A5", "#FC8D62", "#8DA0CB")),
          identical(unname(seen$colours$dex), c("#1B9E77", "#D95F02")))
request <- jsonlite::fromJSON(readLines("request.json", warn = FALSE), simplifyVector = FALSE)
scripted <- seen
request$table <- sandhill_table("counts.csv")
dir.create("guide")
request$figure_directory <- file.path(getwd(), "guide")
request$figure_prefix <- "kept"
request$figure_name <- "correlation"
request$figure_label <- "Sample correlation"
request$figure_quiet <- TRUE
result <- sandhill_quick(request)
if (is.null(result$figures)) stop("Recorded request produced no figure: ", jsonlite::toJSON(result, auto_unbox = TRUE))
stopifnot(identical(seen, scripted))

stopifnot(identical(unname(tools::md5sum("results/redrawn/01-correlation.png")),
                    unname(tools::md5sum("guide/kept-correlation.png"))))
env <- environment(sandhill_quick)
s <- request$settings
palette_from_heatmap <- seen$colours$dex
pca <- NULL
env$expression_plots("pca", counts, s, function(p, ...) pca <<- p)
scale <- ggplot2::ggplot_build(pca)$plot$scales$get_scales("colour")
stopifnot(identical(unname(scale$map(names(palette_from_heatmap))), unname(palette_from_heatmap)))

# A subset keeps its place in the full factor, and a missing value is grey.
s$colours$factor_palettes$dex <- "viridis"
s$group_levels <- letters[1:5]
full <- env$figure_group_colours(s, letters[1:5])
stopifnot(length(unique(full)) == 5L,
          identical(env$figure_group_colours(s, c("b", "e", "No group")), c(full[c(2L, 5L)], "grey60")))
s$colours$factor_palettes$dex <- "okabe_ito"
s$group_levels <- letters[1:10]
stopifnot(identical(env$figure_group_colours(s, c("a", "i")), rep("#0072B2", 2L)))
s$colours$factor_palettes$dex <- "npg"
s$group_levels <- letters[1:11]
stopifnot(identical(env$figure_group_colours(s, c("a", "k")), rep("#E64B35", 2L)))

request$settings$heatmap_annotations <- NULL
request$settings$colours$factor_palettes <- NULL
sandhill_run(request, "guide/default.png")
stopifnot(identical(seen$labels, "dex"), seen$cluster_rows, seen$cluster_cols,
          identical(unname(seen$colours$dex), c("#0072B2", "#D55E00")))
cat("PASSED\n")
"##;
        std::fs::write(at.join("test.R"), test).unwrap();
        let out = std::process::Command::new(rscript)
            .args(["--vanilla", "test.R"])
            .current_dir(at)
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout);
        if stdout.contains("MISSING") {
            eprintln!(
                "skipping heatmap factor bars: pheatmap and its drawing dependencies are needed"
            );
            return;
        }
        assert!(
            out.status.success() && stdout.contains("PASSED"),
            "{stdout}\n{}\n{script}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    /// The made-up study as Bulk RNA-seq from reads, with the counting's
    /// and the full pipeline's Read quality figures and the two countings
    /// compared.
    fn rna_with_read_quality() -> GuidedAnalysis {
        let mut analysis = atac();
        analysis.kind = GuidedKind::BulkRnaseq;
        let quality = analysis
            .steps
            .iter_mut()
            .find(|s| s.id == GuidedStepId::ReadQuality)
            .unwrap();
        for (file, label) in [
            (
                "results/figures/read-pairs-per-sample.png",
                "Read pairs per sample",
            ),
            (
                "results/figures/ribosomal-rna.png",
                "Reads on ribosomal RNA genes",
            ),
            (
                "results/figures/pipeline-where-reads-fall.png",
                "Where the reads fall",
            ),
            (
                "results/figures/pipeline-coverage-along-genes.png",
                "Coverage along genes",
            ),
        ] {
            quality.figures.push(GuidedFigure {
                file: file.into(),
                label: label.into(),
                plot: None,
                table: None,
            });
        }
        analysis
    }

    #[test]
    fn the_saved_low_expression_filter_reaches_the_report_slides_and_script() {
        let mut analysis = rna_with_read_quality();
        let changed = analysis
            .steps
            .iter_mut()
            .find(|s| s.id == GuidedStepId::Changed)
            .unwrap();
        let settings = changed
            .requests
            .iter_mut()
            .find_map(|request| match request {
                QuickRequest::Differential { settings, .. } => Some(settings),
                _ => None,
            })
            .unwrap();
        assert!(
            settings.low_expression.is_none(),
            "older runs keep their defaults"
        );
        settings.low_expression = Some(sandhill_proto::QuickLowExpression {
            min_count: 10,
            min_samples: 4,
        });
        let filter = "Before fitting, genes were kept if their raw count was at least 10 in at least 4 included samples.";
        changed.methods = Some(filter.into());
        let deck = deck(
            &analysis,
            &Extras {
                compared: None,
                compared_figure: None,
                exists: &|_| true,
            },
        );
        let report = guided::report_text_in(&analysis, "2026-12-15", None, None, &|_| true);
        assert!(report.contains(filter));
        let files: HashMap<String, String> = scripts(&analysis, &deck).into_iter().collect();
        assert!(
            files["scripts/00-whole-analysis.R"]
                .contains("\"low_expression\":{\"min_count\":10,\"min_samples\":4}")
        );
        assert!(methods_text(&deck).contains(filter));
    }

    #[test]
    fn every_read_quality_figure_and_the_countings_have_a_script() {
        let analysis = rna_with_read_quality();
        let compared = GuidedFigure {
            file: "results/compare/counts-both-ways.png".into(),
            label: "Each gene’s mean count, both ways".into(),
            plot: None,
            table: None,
        };
        let deck = deck(
            &analysis,
            &Extras {
                compared: None,
                compared_figure: Some(&compared),
                exists: &|_| true,
            },
        );
        let quality: Vec<&DeckFigure> = deck.figures.iter().filter(|f| f.quality).collect();
        assert_eq!(
            quality.len(),
            9,
            "four Read quality, the countings, four Quality check"
        );
        for figure in &quality {
            assert!(figure.script.is_some(), "{} has a script", figure.label);
        }
        let files: HashMap<String, String> = scripts(&analysis, &deck).into_iter().collect();
        for copied in [
            "read-quality.R",
            "pipeline-read-quality.R",
            "compare-counts.R",
        ] {
            assert!(files.contains_key(&format!("scripts/{copied}")), "{copied}");
        }
        let pairs = quality[0].script.as_deref().unwrap();
        assert_eq!(pairs, "scripts/08-read-pairs-per-sample.R");
        assert!(files[pairs].contains(
            "read_pairs_plot(\n  table = \"results/reads/read_quality.tsv\",\n  file = \"results/redrawn/08-read-pairs-per-sample.png\"\n)"
        ));
        let coverage = &files["scripts/11-coverage-along-genes.R"];
        assert!(
            coverage.contains("coverage_along_genes_plot("),
            "{coverage}"
        );
        assert!(coverage.contains(&format!(
            "  coverage = \"{}\",",
            crate::quick::reads::pipeline::quality::COVERAGE
        )));
        assert!(coverage.contains(&format!(
            "  table = \"{}\",",
            crate::quick::reads::pipeline::quality::TABLE
        )));
        let countings = &files["scripts/12-each-gene-s-mean-count-both-ways.R"];
        assert!(
            countings.contains("counts_both_ways_plot(\n  genes = \"results/compare/genes.tsv\","),
            "{countings}"
        );
        let functions = &files["scripts/sandhill-figures.R"];
        for figure in &quality {
            let drawn = file_figure(&figure.file);
            if let Some(drawn) = drawn {
                assert!(
                    functions.contains(&format!("{} <- function(", drawn.function)),
                    "{}",
                    drawn.function
                );
            }
        }
    }

    proptest::proptest! {
        /// A file name from any figure name or comparison: lowercase
        /// letters and digits joined by single dashes, at most 60 long.
        #[test]
        fn slugs_are_plain_file_names(text in ".{0,200}") {
            let made = slug(&text);
            proptest::prop_assert!(!made.is_empty() && made.len() <= 60);
            proptest::prop_assert!(made.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'));
            proptest::prop_assert!(!made.starts_with('-') && !made.ends_with('-') && !made.contains("--"));
        }

        /// Any text as an R string stays one string on one line.
        #[test]
        fn r_strings_hold_any_text(text in ".{0,200}") {
            let quoted = r_string(&text);
            let inner = &quoted[1..quoted.len() - 1];
            proptest::prop_assert!(quoted.starts_with('"') && quoted.ends_with('"'));
            proptest::prop_assert!(!inner.contains('\n') && !inner.contains('\r'));
            let mut escaped = false;
            for c in inner.chars() {
                proptest::prop_assert!(escaped || c != '"', "an unescaped quote in {}", quoted);
                escaped = !escaped && c == '\\';
            }
        }
    }

    #[test]
    fn only_plain_pictures_under_results_are_placed() {
        assert!(safe_picture("results/figures/quality-check-pca.png"));
        assert!(safe_picture("results/compare/counts-both-ways.png"));
        assert!(!safe_picture("results/../secret.png"));
        assert!(!safe_picture("/etc/passwd.png"));
        assert!(!safe_picture("results/figures/a b.png"));
        assert!(!safe_picture("results/figures/x.svg"));
    }
}
