//! Bulk ATAC-seq's Guide after the peaks (Juanjose, 2026-12-06,
//! `docs/design/ui/atacseq/phase2-screens-page.html`): the bulk steps made
//! to work on regions, and Nearby genes and Motifs. The words are the
//! drawings'; the requests run in the analysis's R as the bulk steps do.

use nsh_core::prelude::*;
use sandhill_proto::{
    ATAC_LIBRARY_SIZES, AtacMotifSettings, AtacNearbySettings, GuidedAnalysis, GuidedKind,
    GuidedStatus, GuidedStep, GuidedStepId, QuickNormalise, QuickRequest, QuickResult,
};

use super::view::{
    Shown, bold, column, plot_grid, prose, result_table, row, t, text_tile, thumbnail,
};
use super::{DirectionalCounts, comparison_label, count, finished, outdate_after, step, step_mut};
use crate::look;
use crate::quick::view::{gp, line, small_button};
use crate::welcome::widgets::Kind;
use crate::workbench::Workbench;

/// Nearby genes' table, as the R step saves and assigns it.
pub(crate) const NEARBY_TABLE: &str = "regions_nearby";
pub(crate) const NEARBY_FILE: &str = "results/nearby/regions_nearby.csv";
/// The columns Nearby genes adds to the results: the nearest gene's symbol
/// labels regions, its Ensembl ID gives Pathways its genes.
pub(crate) const NEAREST_GENE: &str = "nearest_gene";
pub(crate) const NEAREST_GENE_ID: &str = "nearest_gene_id";
pub(crate) const PLACE: &str = "place";

type Outputs = &'static [(&'static str, &'static str)];

/// A peaks Guide: Bulk ATAC-seq, or ChIP-seq, CUT&RUN and CUT&Tag, which
/// share its steps after Read quality (`docs/design/chip-cut-plan.md`,
/// section 10).
pub(crate) fn is_atac(analysis: &GuidedAnalysis) -> bool {
    analysis.kind.peaks()
}

fn chip(kind: GuidedKind) -> bool {
    kind == GuidedKind::ChipCut
}

fn ran(analysis: &GuidedAnalysis, id: GuidedStepId) -> bool {
    step(analysis, id).is_some_and(|s| finished(s.status))
}

pub(crate) fn nearby_ran(analysis: &GuidedAnalysis) -> bool {
    ran(analysis, GuidedStepId::NearbyGenes)
}

// ---- Words -------------------------------------------------------------------

/// What a step is for, in the rail before it runs.
pub(crate) fn purpose(kind: GuidedKind, id: GuidedStepId) -> Option<&'static str> {
    if chip(kind) {
        return chip_purpose(id);
    }
    Some(match id {
        GuidedStepId::NearbyGenes => "the gene nearest each region",
        GuidedStepId::Changed => "the regions that differ between groups",
        GuidedStepId::Motifs => "the DNA words in the changed regions",
        GuidedStepId::Pathways => "what the genes near changed regions do together",
        _ => return None,
    })
}

/// What a ChIP-seq step is for, in the rail (drawing `reads-ctcf`):
/// "peaks" where Bulk ATAC-seq says "regions" (Q982).
pub(crate) fn chip_purpose(id: GuidedStepId) -> Option<&'static str> {
    Some(match id {
        GuidedStepId::Samples => "the groups and anything else that differs",
        GuidedStepId::Quality => "do the samples look as expected",
        GuidedStepId::NearbyGenes => "which gene each peak is near",
        GuidedStepId::Changed => "the peaks that differ between groups",
        GuidedStepId::Motifs => "which proteins’ DNA words mark the peaks",
        GuidedStepId::Pathways => "what the genes near changed peaks do",
        GuidedStepId::Report => "figures, tables and methods in one document",
        _ => return None,
    })
}

/// What the open step explains first.
pub(crate) fn explanation(kind: GuidedKind, id: GuidedStepId) -> Option<&'static str> {
    if chip(kind) {
        return chip_explanation(id);
    }
    Some(match id {
        GuidedStepId::NearbyGenes => {
            "Give each region the gene whose start is nearest, and say where the region falls: at a promoter, in a gene or between genes. Find changed regions labels its figures with these genes."
        }
        GuidedStepId::Changed => {
            "Compare the groups and get a fold change and an adjusted p-value for each region."
        }
        GuidedStepId::Motifs => {
            "Find the short DNA words, motifs, that are more common in regions that opened or closed than in the others, and the transcription factors that bind them."
        }
        GuidedStepId::Pathways => {
            "Pathways and other gene sets that stand out among the genes near changed regions. The usual choices are picked; change them if you like."
        }
        _ => return None,
    })
}

/// ChIP-seq's: peaks, gained and lost (section 10, question 10).
fn chip_explanation(id: GuidedStepId) -> Option<&'static str> {
    Some(match id {
        GuidedStepId::NearbyGenes => {
            "Give each peak the gene whose start is nearest, and say where the peak falls: at a promoter, in a gene or between genes. Find changed regions labels its figures with these genes."
        }
        GuidedStepId::Changed => {
            "Compare the groups and get a fold change and an adjusted p-value for each peak: gained where the second group has more signal, lost where it has less."
        }
        GuidedStepId::Motifs => {
            "Find the short DNA words, motifs, that are more common in peaks that were gained or lost than in the others, and the transcription factors that bind them."
        }
        GuidedStepId::Pathways => {
            "Pathways and other gene sets that stand out among the genes near changed peaks. The usual choices are picked; change them if you like."
        }
        _ => return None,
    })
}

/// What to look at once a step has run.
pub(crate) fn look_at(kind: GuidedKind, id: GuidedStepId) -> Option<&'static str> {
    if chip(kind) {
        return chip_look_at(id);
    }
    Some(match id {
        GuidedStepId::NearbyGenes => {
            "most of a cell’s open DNA sits away from gene starts, in introns and between genes, where enhancers are. A study with nearly every region at a promoter may have found little else."
        }
        GuidedStepId::Changed => {
            "the MA plot first: most regions should sit on the zero line. A cloud lifted above or below it means the normalising doesn’t suit this study, and Change… offers the other way. Then, on the volcano, the farther a dot is from zero, the more that region opened (right) or closed (left); higher dots have smaller adjusted p-values. Each label is the region’s nearest gene."
        }
        GuidedStepId::Motifs => {
            "read the heatmap from left to right: the most opened bin is on the right, and a motif dark there is common in regions that opened. Then the motifs against the genome: a factor open everywhere, changed or not, shows there and not in the heatmap. Factors of one family bind almost the same word, so a motif points to a family more than to one factor."
        }
        GuidedStepId::Pathways => {
            "in the dot plots, each dot is a term: further right, a larger share of the genes near changed regions are in it; bigger dots hold more genes, and the colour shows how sure."
        }
        _ => return None,
    })
}

fn chip_look_at(id: GuidedStepId) -> Option<&'static str> {
    Some(match id {
        GuidedStepId::NearbyGenes => {
            "where the peaks fall says what the protein does: a factor at enhancers sits mostly in introns and between genes, one at promoters near gene starts. H3K4me3 sits at promoters; H3K27me3 and H3K36me3 cover genes."
        }
        GuidedStepId::Changed => {
            "the MA plot first. When the treatment brings the protein to the DNA, as androgen brings its receptor, a whole cloud of peaks lifted above zero can be the result itself: tens of thousands of places newly bound. Reads in regions, under Change…, would hide it, so keep it for groups that should bind alike. Then, on the volcano, the farther a dot is from zero, the more that peak gained (right) or lost (left); higher dots have smaller adjusted p-values. Each label is the peak’s nearest gene."
        }
        GuidedStepId::Motifs => {
            "read the heatmap from left to right: the most gained bin is on the right, and a motif dark there is common in peaks that were gained. Then the motifs against the genome: the antibody’s own protein, or its family, should come first there, gained or not. Factors of one family bind almost the same word, so a motif points to a family more than to one factor."
        }
        GuidedStepId::Pathways => {
            "in the dot plots, each dot is a term: further right, a larger share of the genes near changed peaks are in it; bigger dots hold more genes, and the colour shows how sure."
        }
        _ => return None,
    })
}

/// What a step makes, listed before it runs.
pub(crate) fn outputs(kind: GuidedKind, id: GuidedStepId) -> Option<(Outputs, Outputs)> {
    if chip(kind) {
        return chip_outputs(id);
    }
    Some(match id {
        GuidedStepId::Quality => (
            &[
                (
                    "Library sizes",
                    "Compare usable fragments in each sample, and the part in regions.",
                ),
                (
                    "Count distribution",
                    "Compare how counts are spread in each sample.",
                ),
                ("PCA", "See which samples look alike overall."),
                (
                    "Sample correlation",
                    "Check how closely each pair of samples agrees.",
                ),
            ],
            &[],
        ),
        GuidedStepId::NearbyGenes => (
            &[
                (
                    "Where the regions fall",
                    "See the share of regions at promoters, in genes and between genes.",
                ),
                (
                    "Distance to the nearest gene start",
                    "See how far regions sit from gene starts, upstream and downstream.",
                ),
            ],
            &[(
                "Regions and nearest genes",
                "Read each region’s nearest gene, its distance and where it falls.",
            )],
        ),
        GuidedStepId::Changed => (
            &[
                (
                    "MA plot",
                    "See whether most regions sit on zero, and how fold change varies with the counts.",
                ),
                (
                    "Volcano",
                    "See the size of each change and the evidence for it.",
                ),
                (
                    "Heatmap",
                    "The 50 most changed regions each way across the samples.",
                ),
            ],
            &[
                (
                    "All results",
                    "Read the fold changes and adjusted p-values for every region.",
                ),
                (
                    "Changed regions",
                    "See only the regions that pass the cutoffs.",
                ),
            ],
        ),
        GuidedStepId::Motifs => (
            &[
                (
                    "Motifs by bin",
                    "See which motifs stand out in each bin, from most closed to most opened.",
                ),
                (
                    "The bins",
                    "See how the changed regions were split by fold change.",
                ),
                (
                    "Motifs against the genome",
                    "See which motifs are common in all open regions, against the rest of the genome.",
                ),
            ],
            &[
                (
                    "Enriched motifs",
                    "Read each motif’s transcription factor and adjusted p in each bin.",
                ),
                (
                    "Motifs against the genome",
                    "Read how much more common each motif is in open regions than in the genome, also for opened, unchanged and closed regions.",
                ),
            ],
        ),
        GuidedStepId::Pathways => (
            &[
                (
                    "Dot plot",
                    "Compare the share of genes near changed regions in each term.",
                ),
                (
                    "Bar plot",
                    "See terms associated with opened and closed regions.",
                ),
            ],
            &[
                (
                    "Opened terms",
                    "Read the terms found among genes near opened regions.",
                ),
                (
                    "Closed terms",
                    "Read the terms found among genes near closed regions.",
                ),
            ],
        ),
        _ => return None,
    })
}

/// ChIP-seq's: usable reads, peaks, gained and lost.
fn chip_outputs(id: GuidedStepId) -> Option<(Outputs, Outputs)> {
    Some(match id {
        GuidedStepId::Quality => (
            &[
                (
                    "Library sizes",
                    "Compare usable reads (fragments, for paired-end reads) in each sample, and the part in peaks.",
                ),
                (
                    "Count distribution",
                    "Compare how counts are spread in each sample.",
                ),
                ("PCA", "See which samples look alike overall."),
                (
                    "Sample correlation",
                    "Check how closely each pair of samples agrees.",
                ),
            ],
            &[],
        ),
        GuidedStepId::NearbyGenes => (
            &[
                (
                    "Where the peaks fall",
                    "See the share of peaks at promoters, in genes and between genes.",
                ),
                (
                    "Distance to the nearest gene start",
                    "See how far peaks sit from gene starts, upstream and downstream.",
                ),
            ],
            &[(
                "Peaks and nearest genes",
                "Read each peak’s nearest gene, its distance and where it falls.",
            )],
        ),
        GuidedStepId::Changed => (
            &[
                (
                    "MA plot",
                    "See whether most peaks sit on zero, and how fold change varies with the counts.",
                ),
                (
                    "Volcano",
                    "See the size of each change and the evidence for it.",
                ),
                (
                    "Heatmap",
                    "The 50 most changed peaks each way across the samples.",
                ),
            ],
            &[
                (
                    "All results",
                    "Read the fold changes and adjusted p-values for every peak.",
                ),
                (
                    "Changed regions",
                    "See only the peaks that pass the cutoffs.",
                ),
            ],
        ),
        GuidedStepId::Motifs => (
            &[
                (
                    "Motifs by bin",
                    "See which motifs stand out in each bin, from most lost to most gained.",
                ),
                (
                    "The bins",
                    "See how the changed peaks were split by fold change.",
                ),
                (
                    "Motifs against the genome",
                    "See which motifs are common in all peaks, against the rest of the genome.",
                ),
            ],
            &[
                (
                    "Enriched motifs",
                    "Read each motif’s transcription factor and adjusted p in each bin.",
                ),
                (
                    "Motifs against the genome",
                    "Read how much more common each motif is in peaks than in the genome, also for gained, unchanged and lost peaks.",
                ),
            ],
        ),
        GuidedStepId::Pathways => (
            &[
                (
                    "Dot plot",
                    "Compare the share of genes near changed peaks in each term.",
                ),
                (
                    "Bar plot",
                    "See terms associated with gained and lost peaks.",
                ),
            ],
            &[
                (
                    "Gained terms",
                    "Read the terms found among genes near gained peaks.",
                ),
                (
                    "Lost terms",
                    "Read the terms found among genes near lost peaks.",
                ),
            ],
        ),
        _ => return None,
    })
}

/// The rail's line once a step has run, where ATAC-seq says it otherwise.
pub(crate) fn summary(step: &GuidedStep, bulk: String) -> String {
    match step.id {
        GuidedStepId::Changed => bulk
            .replace("changed genes", "changed regions")
            .replace("changed gene", "changed region"),
        GuidedStepId::Motifs if finished(step.status) && genome_only(step) => {
            "against the genome only".into()
        }
        // "182,406 regions near 19,288 genes; 21% at promoters."
        GuidedStepId::NearbyGenes if finished(step.status) => bulk
            .split(';')
            .next()
            .unwrap_or(&bulk)
            .trim_end_matches('.')
            .to_owned(),
        _ => bulk,
    }
}

/// The footer's reason a step can't run yet.
pub(crate) fn problem(analysis: &GuidedAnalysis, id: GuidedStepId) -> Option<&'static str> {
    analysis.waits_for(id).map(|(_, words)| words)
}

pub(crate) fn run_label(id: GuidedStepId, ran_before: bool) -> Option<&'static str> {
    Some(match id {
        GuidedStepId::NearbyGenes => "Find Nearby Genes",
        GuidedStepId::Changed => "Find Changed Regions",
        // JASPAR is downloaded once, the first time Motifs runs.
        GuidedStepId::Motifs if !ran_before => "Download and Find Motifs",
        GuidedStepId::Motifs => "Find Motifs",
        _ => return None,
    })
}

/// JASPAR's download, said until Motifs has run once in the analysis.
pub(crate) fn motifs_download(analysis: &GuidedAnalysis) -> Option<String> {
    (!ran(analysis, GuidedStepId::Motifs)).then(|| {
        format!(
            "JASPAR 2024’s motifs ({:.1} MB): downloaded once into {}, then offline. Free to use with credit (CC BY 4.0).",
            sandhill_proto::JASPAR_BYTES as f64 / 1e6,
            sandhill_proto::ATAC_MOTIFS_DIR
        )
    })
}

/// Find changed regions' choice of library sizes, and its answers, as its
/// page and History name them.
pub(crate) const NORMALISE_BY: &str = "Normalise by";

pub(crate) const fn normalise_name(chosen: QuickNormalise) -> &'static str {
    match chosen {
        QuickNormalise::Spike => "E. coli spike-in",
        QuickNormalise::Library => "Usable fragments",
        QuickNormalise::Regions => "Reads in regions",
    }
}

// ---- Requests -----------------------------------------------------------------

/// ATAC-seq's Quality check: usable fragments as library sizes.
pub(crate) fn quality_settings(
    settings: &mut sandhill_proto::QuickSettings,
    analysis: &GuidedAnalysis,
) {
    settings.library_sizes = Some(ATAC_LIBRARY_SIZES.into());
    settings.regions = true;
    settings.chip = chip(analysis.kind);
    // Paired-end ChIP-seq counts fragments, as Read quality says them.
    settings.fragments = settings.chip && paired_reads(analysis);
}

/// Every kept sample's reads are paired-end.
fn paired_reads(analysis: &GuidedAnalysis) -> bool {
    analysis.reads.as_ref().is_some_and(|reads| {
        let kept: Vec<_> = reads
            .selection
            .samples
            .iter()
            .filter(|sample| sample.included)
            .collect();
        !kept.is_empty()
            && kept
                .iter()
                .all(|sample| sample.lanes.iter().all(|lane| lane.read2.is_some()))
    })
}

/// ATAC-seq's Find changed regions: usable fragments (or the counts in the
/// regions), and Nearby genes' columns carried into the results.
pub(crate) fn changed_settings(
    settings: &mut sandhill_proto::QuickDeSettings,
    normalise: QuickNormalise,
    nearby: bool,
    analysis: &GuidedAnalysis,
) {
    settings.chip = chip(analysis.kind);
    // Paired-end ChIP-seq is normalised by usable fragments, as Read
    // quality counts them.
    settings.fragments = settings.chip && paired_reads(analysis);
    settings.library_sizes = Some(ATAC_LIBRARY_SIZES.into());
    settings.normalise = Some(normalise);
    if nearby {
        settings.annotation_file = Some(NEARBY_FILE.into());
        settings.label = Some(NEAREST_GENE.into());
    }
}

/// The result plots' settings for regions: opened and closed, labelled by
/// the nearest gene.
pub(crate) fn plot_settings(
    settings: &mut sandhill_proto::QuickSettings,
    nearby: bool,
    kind: GuidedKind,
) {
    settings.regions = true;
    settings.chip = chip(kind);
    if nearby {
        settings.label = Some(NEAREST_GENE.into());
    }
}

fn motif_output(table: &str) -> String {
    let base: String = table.chars().take(50).collect();
    format!("motifs_{base}")
}

impl Workbench {
    /// Nearby genes: each consensus region's nearest gene, with ChIPseeker
    /// and the release's gene table, made once.
    pub fn guided_run_nearby(&self) {
        let Some((mut requests, table)) = self.guided_load_counts() else {
            return self.quick_fail("The region counts haven't loaded yet.");
        };
        let Some(gene) = table.gene.as_ref().and_then(|g| g.usable().cloned()) else {
            return self.quick_fail("The region counts have no region ID column.");
        };
        let (chip, wide) = self
            .with_quick_untracked(|q| {
                q.analysis.as_ref().map(|a| {
                    let chip = a.kind == GuidedKind::ChipCut;
                    (chip, chip && !a.chip_target().narrow())
                })
            })
            .flatten()
            .unwrap_or_default();
        requests.push(QuickRequest::AtacNearby {
            table: table.name.clone(),
            settings: Box::new(AtacNearbySettings {
                chip,
                wide,
                gene,
                promoter: sandhill_proto::ATAC_PROMOTER,
                output: NEARBY_TABLE.into(),
                regions: String::new(),
                gtf: String::new(),
                gene_table: String::new(),
                directory: String::new(),
            }),
        });
        self.guided_run(
            Some(GuidedStepId::NearbyGenes),
            if chip {
                "Finding each peak’s nearest gene…"
            } else {
                "Finding each region’s nearest gene…"
            },
            requests,
            async |wb, requests, mut results| {
                let found: QuickResult = results.pop().unwrap_or_default();
                wb.guided_commit(|analysis| {
                    if let Some(step) = step_mut(analysis, GuidedStepId::NearbyGenes) {
                        step.status = GuidedStatus::Done;
                        step.requests = requests;
                        step.outputs = vec![NEARBY_FILE.into()];
                        step.set_figures(found.figures);
                        step.sentence = found.sentence;
                        step.methods = found.facts["methods"].as_str().map(str::to_owned);
                        step.facts = found.facts;
                    }
                    outdate_after(analysis, GuidedStepId::NearbyGenes);
                })
                .await;
            },
        );
    }

    /// Motifs: monaLisa on each comparison's changed regions.
    pub fn guided_run_motifs(&self) {
        let results = self.guided_results();
        if results.is_empty() {
            return self.quick_fail("Find changed regions first.");
        }
        let Some(cutoffs) = self.with_quick_untracked(|q| q.card.cutoffs) else {
            return;
        };
        let chip = self
            .with_quick_untracked(|q| q.analysis.as_ref().map(|a| a.kind))
            .flatten()
            == Some(GuidedKind::ChipCut);
        let mut requests = Vec::new();
        for (table, comparison) in &results {
            let (Some(gene), Some(fc), Some(padj)) = (
                table.gene.as_ref().and_then(|g| g.usable().cloned()),
                table.fc.as_ref().and_then(|g| g.usable().cloned()),
                table.padj.as_ref().and_then(|g| g.usable().cloned()),
            ) else {
                return self.quick_fail("Find changed regions again: its table can't be read.");
            };
            requests.push(QuickRequest::Load {
                file: table.file.clone(),
                sheet: None,
                name: table.name.clone(),
            });
            requests.push(QuickRequest::AtacMotifs {
                table: table.name.clone(),
                settings: Box::new(AtacMotifSettings {
                    chip,
                    gene,
                    fc,
                    padj,
                    human: false,
                    cutoffs,
                    per_bin: sandhill_proto::ATAC_MOTIFS_PER_BIN,
                    genome_regions: sandhill_proto::ATAC_MOTIFS_GENOME_REGIONS,
                    seed: 1,
                    width: 200,
                    cores: 0,
                    output: motif_output(&table.name),
                    comparison: Some(comparison.clone()),
                    regions: String::new(),
                    genome: String::new(),
                    jaspar: String::new(),
                    jaspar_url: String::new(),
                    jaspar_bytes: 0,
                    jaspar_md5: String::new(),
                    directory: String::new(),
                    pwms: None,
                }),
            });
        }
        self.guided_run(
            Some(GuidedStepId::Motifs),
            "Finding motifs…",
            requests,
            async |wb, requests, results| {
                let mut facts = Vec::new();
                let mut figures = Vec::new();
                let mut outputs = Vec::new();
                let mut sentence = None;
                let mut methods = None;
                for (request, result) in requests.iter().zip(results) {
                    let QuickRequest::AtacMotifs { settings, .. } = request else {
                        continue;
                    };
                    // The bins' table; none when only the genome was
                    // compared (fewer than 10 changed, Q1232).
                    let main = result.table.as_ref().map(|table| table.file.clone());
                    outputs.extend(main.clone());
                    // Motifs against the genome's table (Q903-Q908).
                    let genome: Vec<String> = result
                        .tables
                        .iter()
                        .map(|table| table.file.clone())
                        .collect();
                    outputs.extend(genome.iter().cloned());
                    figures.extend(result.figures);
                    sentence = sentence.or(result.sentence);
                    if methods.is_none() {
                        methods = result.facts["methods"].as_str().map(str::to_owned);
                    }
                    let mut entry = result.facts;
                    entry["table"] = serde_json::Value::String(settings.output.clone());
                    if let Some(c) = &settings.comparison {
                        entry["comparison"] = serde_json::Value::String(comparison_label(c));
                    }
                    if let Some(file) = main {
                        entry["file"] = serde_json::Value::String(file);
                    }
                    if let Some(file) = genome.first() {
                        entry["genome_file"] = serde_json::Value::String(file.clone());
                    }
                    facts.push(entry);
                }
                wb.guided_commit(|analysis| {
                    if let Some(step) = step_mut(analysis, GuidedStepId::Motifs) {
                        step.status = GuidedStatus::Done;
                        step.requests = requests;
                        step.outputs = outputs;
                        step.set_figures(figures);
                        step.sentence = sentence;
                        step.methods = methods;
                        step.facts = serde_json::json!({ "comparisons": facts });
                    }
                    outdate_after(analysis, GuidedStepId::Motifs);
                })
                .await;
            },
        );
    }
}

// ---- Views ------------------------------------------------------------------

/// The step's own lines under its explanation, before it runs.
pub(crate) fn lines(s: &Shown, id: GuidedStepId) -> Option<View> {
    let p = gp();
    let mut body = column().max_w(|| px(look::reading_measure()));
    match id {
        GuidedStepId::NearbyGenes => {
            let release = s
                .analysis
                .reads
                .as_ref()
                .and_then(|reads| reads.pipeline.as_deref())
                .map(|pipeline| format!("GENCODE {}", pipeline.reference.release))
                .unwrap_or_else(|| "the reference".into());
            body = body
                .child(t(format!(
                    "Promoters: within {} kb either side of a gene start, ChIPseeker’s default.",
                    sandhill_proto::ATAC_PROMOTER / 1000
                )))
                .child(line(
                    format!(
                        "The gene table is made once from {release}’s annotation on {} and kept with the reference: a few minutes, the first time.",
                        crate::welcome::host_label(&s.wb.host)
                    ),
                    p.muted,
                ));
        }
        GuidedStepId::Changed => {
            body = body.child(t(normalise_line(
                normalise(s.q.de.normalise, &s.analysis),
                &s.analysis,
            )));
        }
        GuidedStepId::Motifs => {
            let w = s.analysis.kind.region_words();
            let things = if w.chip { "peaks" } else { "regions" };
            body = body
                .child(t(format!(
                    "The changed {things} in five bins by fold change, the {} in two and the {} in three, with the unchanged {things} as the reference between them; up to {} {things} are picked from each bin, the same way every time.",
                    w.down(),
                    w.up(),
                    count(u64::from(sandhill_proto::ATAC_MOTIFS_PER_BIN))
                )))
                .child(t(format!(
                    "Each {} is read as the 200 bases around its summit, and searched for JASPAR 2024’s core vertebrate motifs with monaLisa, whose test follows HOMER’s.",
                    if w.chip { "peak" } else { "region" }
                )))
                .child(t(format!(
                    "Against the genome: {} {}, the same ones every time, against random stretches of the rest of the genome with the same GC content.",
                    count(u64::from(sandhill_proto::ATAC_MOTIFS_GENOME_REGIONS)),
                    w.regions()
                )));
            if let Some(words) = motifs_download(&s.analysis) {
                body = body.child(
                    view()
                        .flex_row()
                        .items_start()
                        .gap(px(look::GAP_4))
                        .child(view().mt(px(look::GAP_2)).child(crate::icons::icon(
                            "doc.download",
                            look::icon_small,
                            p.muted,
                        )))
                        .child(line(words, p.muted)),
                );
            }
        }
        GuidedStepId::Pathways => {
            body = body.child(prose(
                match (
                    s.q.card.enrichment.promoters_only,
                    chip(s.analysis.kind),
                ) {
                    (true, false) => {
                        "The genes nearest to opened regions at promoters, and to closed ones, apart; against every gene with a tested region at its promoter."
                    }
                    (false, false) => {
                        "The genes nearest to opened regions, and to closed regions, apart; against every gene nearest to a tested region."
                    }
                    (true, true) => {
                        "The genes nearest to gained peaks at promoters, and to lost ones, apart; against every gene with a tested peak at its promoter."
                    }
                    (false, true) => {
                        "The genes nearest to gained peaks, and to lost peaks, apart; against every gene nearest to a tested peak."
                    }
                },
            ));
        }
        _ => return None,
    }
    Some(body)
}

/// CUT&RUN or CUT&Tag with E. coli DNA named in Your reads (Q976).
pub(crate) fn spike_in(analysis: &GuidedAnalysis) -> bool {
    analysis.chip().is_some_and(|chip| {
        chip.method.is_cut() && chip.spike_in == sandhill_proto::ChipSpikeIn::EColi
    })
}

/// CUT&RUN or CUT&Tag.
pub(crate) fn cut(analysis: &GuidedAnalysis) -> bool {
    analysis.chip().is_some_and(|chip| chip.method.is_cut())
}

/// Find changed regions' normalising: the one chosen under Change…, else
/// the analysis's default: the E. coli spike-in when it was named in Your
/// reads (Q1218), else each sample's usable fragments (DiffBind's).
pub(crate) fn normalise(
    chosen: Option<QuickNormalise>,
    analysis: &GuidedAnalysis,
) -> QuickNormalise {
    match chosen {
        // The spike-in only where it was named.
        Some(QuickNormalise::Spike) if !spike_in(analysis) => QuickNormalise::Library,
        Some(chosen) => chosen,
        None if spike_in(analysis) => QuickNormalise::Spike,
        None => QuickNormalise::Library,
    }
}

/// Find changed regions' normalising line: ChIP-seq's paired-end reads
/// are usable fragments, as Read quality says them.
fn normalise_line(normalise: QuickNormalise, analysis: &GuidedAnalysis) -> &'static str {
    if cut(analysis) {
        let igg = analysis
            .reads
            .as_ref()
            .and_then(|reads| reads.atac.as_ref())
            .is_some_and(|atac| atac.assignments.iter().any(|row| row.is_control()));
        return match (normalise, igg) {
            (QuickNormalise::Spike, _) => {
                "Normalised by each sample’s E. coli spike-in read pairs, as DiffBind does with a spike-in."
            }
            (QuickNormalise::Library, true)
                if analysis
                    .reads
                    .as_ref()
                    .and_then(|reads| reads.atac.as_ref())
                    .and_then(|atac| sandhill_proto::CutCaller::of(&atac.assignments))
                    == Some(sandhill_proto::CutCaller::Macs2) =>
            {
                "Normalised by each sample’s usable fragments, DiffBind’s default. The Input DNA isn’t counted: each sample’s peaks were found against its own."
            }
            (QuickNormalise::Library, true) => {
                "Normalised by each sample’s usable fragments, DiffBind’s default. The IgG aren’t counted: each sample’s peaks were found against its own."
            }
            (QuickNormalise::Library, false) => {
                "Normalised by each sample’s usable fragments, DiffBind’s default."
            }
            (QuickNormalise::Regions, _) => {
                "Normalised by the counts in the peaks (Reads in regions)."
            }
        };
    }
    match (normalise, chip(analysis.kind), paired_reads(analysis)) {
        (QuickNormalise::Library, false, _) => {
            "Normalised by each sample’s usable fragments, DiffBind’s default."
        }
        (QuickNormalise::Library, true, false) => {
            "Normalised by each sample’s usable reads, DiffBind’s default. Controls aren’t counted: each sample’s peaks were found against its own."
        }
        (QuickNormalise::Library, true, true) => {
            "Normalised by each sample’s usable fragments, DiffBind’s default. Controls aren’t counted: each sample’s peaks were found against its own."
        }
        (QuickNormalise::Regions, false, _) => {
            "Normalised by the counts in the regions (Reads in regions)."
        }
        (QuickNormalise::Regions, true, _) => {
            "Normalised by the counts in the peaks (Reads in regions)."
        }
        // Only CUT&RUN and CUT&Tag name a spike-in, answered above.
        (QuickNormalise::Spike, _, _) => {
            "Normalised by each sample’s E. coli spike-in read pairs, as DiffBind does with a spike-in."
        }
    }
}

/// The numbers opened, closed and in all, in the project's colours
/// (`docs/design/figure-options-plan.md`), PubOmixR's unless it chose
/// others: each colour on light, its light shade on dark.
pub(crate) fn region_tiles(
    counts: DirectionalCounts,
    total: &'static str,
    colours: &sandhill_proto::QuickColours,
    words: sandhill_proto::RegionWords,
) -> View {
    let p = gp();
    let hex = |code: &str, fallback: u32| {
        rgb(sandhill_proto::parse_colour(code).map_or(fallback, |c| c.as_u32())).to_hsla()
    };
    let opened = AdaptiveColor::new(
        hex(&colours.higher, 0xe41a1c),
        hex(&colours.higher_light, 0xfb9a99),
    );
    let closed = AdaptiveColor::new(
        hex(&colours.lower, 0x1f78b4),
        hex(&colours.lower_light, 0xa6cee3),
    );
    row()
        .gap(px(look::GAP_6))
        .child(text_tile(words.up_title(), count(counts.up), opened))
        .child(text_tile(words.down_title(), count(counts.down), closed))
        .child(text_tile(total, count(counts.total), p.text))
}

/// Find changed regions' way into the Signal (Juanjose, 2026-12-07,
/// question GB2, `docs/design/done/genome-browser-plan.md`, section 5): Show
/// the Signal, and a short table of the most changed regions, biggest
/// change first as the Signal's list starts; the mark at the end of a row
/// opens the Signal at that region, chosen in its list.
pub(crate) fn most_changed(s: &Shown) -> Option<View> {
    if !s.wb.signal_possible() {
        return None;
    }
    let p = gp();
    let words = s.analysis.kind.region_words();
    let show = s.wb.clone();
    let header = view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_8))
        .child(bold("Most changed regions"))
        .child(view().flex_1())
        .child(
            small_button("Show the Signal", Kind::Plain, true, move || {
                show.show_signal(None)
            })
            .test_id("atac-changed-show-signal"),
        );
    let wb = s.wb.clone();
    let table = dynamic(move || {
        let Some(top) = wb.signal_top() else {
            return line("Reading the most changed regions…", p.muted).into_element();
        };
        if top.rows.is_empty() {
            return line("No region passed the cutoffs.", p.muted).into_element();
        }
        let (opened, closed) = crate::panes::signal::change_colours(&wb);
        let cell = |w: f32| {
            view()
                .flex_row()
                .items_center()
                .w(px(w))
                .flex_none()
                .min_w(px(0.0))
        };
        let muted = |said: &str| t(said.to_string()).text_color(p.muted).number_of_lines(1);
        let mut rows = column().gap(px(0.0)).test_id("atac-most-changed").child(
            view()
                .flex_row()
                .items_center()
                .h(move || px(look::dense_row()))
                .px(px(look::GAP_6))
                .border_b(px(look::HAIRLINE))
                .border_b_color(p.line)
                .child(cell(92.0).child(muted("Change")))
                .child(cell(84.0).justify_end().child(muted("Fold change")))
                .child(cell(12.0))
                .child(view().flex_1().min_w(px(0.0)).child(muted("Region")))
                .child(cell(120.0).child(muted("Nearest gene")))
                .child(cell(24.0)),
        );
        for (at, change) in top.rows.iter().enumerate() {
            let up = change.fold > 0.0;
            let go = wb.clone();
            let id = change.id.clone();
            rows = rows.child(
                view()
                    .flex_row()
                    .items_center()
                    .h(move || px(look::dense_row()))
                    .px(px(look::GAP_6))
                    .child(
                        cell(92.0)
                            .gap(px(look::GAP_4))
                            .child(t(if up { "▲" } else { "▼" }).text_color(if up {
                                opened
                            } else {
                                closed
                            }))
                            .child(t(if up {
                                words.up_title()
                            } else {
                                words.down_title()
                            })),
                    )
                    .child(cell(84.0).justify_end().child(
                        t(crate::panes::signal::place::fold_said(change.fold)).tabular_nums(),
                    ))
                    .child(cell(12.0))
                    .child(
                        view().flex_1().min_w(px(0.0)).child(
                            t(crate::panes::signal::place::place_said(
                                &change.chromosome,
                                change.start,
                                change.end,
                            ))
                            .tabular_nums()
                            .number_of_lines(1)
                            .select_text(),
                        ),
                    )
                    .child(cell(120.0).child(t(change.gene.clone()).italic().number_of_lines(1)))
                    .child(
                        cell(24.0).justify_center().child(
                            look::icon_button("signal", false, || false)
                                .label("Show in the Signal".to_string())
                                .tooltip(look::tip("Show in the Signal"))
                                .test_id(&format!("atac-most-changed-{at}"))
                                .on_press(move || go.show_signal_region(id.clone())),
                        ),
                    ),
            );
        }
        rows.into_element()
    });
    Some(
        column()
            .w_full()
            .max_w(px(
                2.0 * crate::guide::figures::FIGURE_MAX_WIDTH + look::GAP_6
            ))
            .child(header)
            .child(table),
    )
}

/// Nearby genes, once it has run: tiles, figures and the table.
pub(crate) fn nearby_results(s: &Shown, step: &GuidedStep) -> View {
    let p = gp();
    let number = |key: &str| step.facts[key].as_u64().unwrap_or(0);
    let promoters = step.facts["promoters"].as_f64().unwrap_or(0.0);
    let wb = s.wb.clone();
    column()
        .child(
            row()
                .gap(px(look::GAP_6))
                .child(text_tile(
                    if chip(s.analysis.kind) {
                        "Peaks"
                    } else {
                        "Regions"
                    },
                    count(number("regions")),
                    p.text,
                ))
                .child(text_tile("Genes", count(number("genes")), p.text))
                .child(text_tile(
                    "At promoters",
                    format!("{}%", promoters.round()),
                    p.text,
                ))
                // A wide mark's peaks that cover all or part of a gene.
                .children(
                    step.facts["covering"]
                        .as_u64()
                        .map(|n| text_tile("Cover a gene", count(n), p.text)),
                ),
        )
        .child(plot_grid(
            step.figures
                .iter()
                .map(|f| thumbnail(&s.wb, step.id, f))
                .collect(),
        ))
        .child(result_table(
            if chip(s.analysis.kind) {
                "Peaks and nearest genes"
            } else {
                "Regions and nearest genes"
            },
            small_button("Open Table", Kind::Plain, !s.busy(), move || {
                wb.sc_open_result_table(NEARBY_TABLE.into(), NEARBY_FILE.into())
            }),
        ))
}

/// Motifs, once it has run: for each comparison, its line, tiles,
/// figures and table.
/// Motifs with fewer than 10 changed (Juanjose, 2026-12-10, Q1232, as
/// drawn in `docs/design/ui/chip-cut/nothing-changed-page.html`).
pub(crate) fn genome_only_line(chip: bool) -> &'static str {
    if chip {
        "Fewer than 10 regions changed, so the changed regions weren’t tested. The motifs below compare all of the antibody’s peaks with the genome: the factor’s own motif should be near the top."
    } else {
        "Fewer than 10 regions changed, so the changed regions weren’t tested. The motifs below compare all the open regions with the genome."
    }
}

/// What to look at in Motifs compared only with the genome (Q1232).
pub(crate) fn genome_only_look_at(kind: GuidedKind) -> &'static str {
    if chip(kind) {
        "the motifs against the genome: the antibody’s own protein, or its family, should come first. If it is far down or missing, the antibody may have found little. Factors of one family bind almost the same word, so a motif points to a family more than to one factor."
    } else {
        "the motifs against the genome: the factors whose words mark the open regions come first. Factors of one family bind almost the same word, so a motif points to a family more than to one factor."
    }
}

/// Every comparison's Motifs compared only with the genome.
pub(crate) fn genome_only(step: &GuidedStep) -> bool {
    step.facts["comparisons"].as_array().is_some_and(|rows| {
        !rows.is_empty()
            && rows
                .iter()
                .all(|row| row["genome_only"].as_bool() == Some(true))
    })
}

pub(crate) fn motifs_results(s: &Shown, step: &GuidedStep) -> View {
    let p = gp();
    let hex = |c: u32| rgb(c).to_hsla();
    let opened = AdaptiveColor::new(hex(0xe41a1c), hex(0xfb9a99));
    let closed = AdaptiveColor::new(hex(0x1f78b4), hex(0xa6cee3));
    let words = s.analysis.kind.region_words();
    let things = if words.chip { "peaks" } else { "regions" };
    let mut body = view().gap(px(look::GAP_8));
    let comparisons = step.facts["comparisons"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let several = comparisons.len() > 1;
    for entry in comparisons {
        let number = |key: &str| entry[key].as_u64().unwrap_or(0);
        let table = entry["table"].as_str().unwrap_or_default().to_owned();
        let file = entry["file"].as_str().unwrap_or_default().to_owned();
        let mut group = column();
        if several && let Some(label) = entry["comparison"].as_str() {
            group = group.child(bold(label.to_owned()));
        }
        // Fewer than 10 changed (Q1232): only the genome was compared.
        if entry["genome_only"].as_bool() == Some(true) {
            let genome = entry["genome_file"].as_str().unwrap_or_default().to_owned();
            let wb = s.wb.clone();
            let name = format!("{table}-genome");
            body = body.child(
                group
                    .child(t(genome_only_line(words.chip)).test_id("motifs-genome-only"))
                    .child(plot_grid(
                        step.figures
                            .iter()
                            .filter(|f| f.file.contains(&format!("-{table}.")))
                            .map(|f| thumbnail(&s.wb, step.id, f))
                            .collect(),
                    ))
                    .child(result_table(
                        "Motifs against the genome",
                        small_button(
                            "Open Table",
                            Kind::Plain,
                            !s.busy() && !genome.is_empty(),
                            move || wb.sc_open_result_table(name.clone(), genome.clone()),
                        ),
                    )),
            );
            continue;
        }
        group = group
            .child(line(
                format!(
                    "monaLisa · JASPAR 2024 · {} of {} changed {things} in 5 bins",
                    count(number("used")),
                    count(number("changed"))
                ),
                p.muted,
            ))
            .child(
                row()
                    .gap(px(look::GAP_6))
                    .child(text_tile(
                        if words.chip {
                            "Motifs, most gained"
                        } else {
                            "Motifs, most opened"
                        },
                        count(number("most_opened")),
                        opened,
                    ))
                    .child(text_tile(
                        if words.chip {
                            "Motifs, most lost"
                        } else {
                            "Motifs, most closed"
                        },
                        count(number("most_closed")),
                        closed,
                    ))
                    .child(text_tile("In any bin", count(number("enriched")), p.text)),
            )
            .child(plot_grid(
                step.figures
                    .iter()
                    .filter(|f| f.file.contains(&format!("-{table}.")))
                    .map(|f| thumbnail(&s.wb, step.id, f))
                    .collect(),
            ));
        let wb = s.wb.clone();
        group = group.child(result_table(
            "Enriched motifs",
            small_button(
                "Open Table",
                Kind::Plain,
                !s.busy() && !file.is_empty(),
                move || wb.sc_open_result_table(table.clone(), file.clone()),
            ),
        ));
        body = body.child(group);
    }
    body
}

#[cfg(test)]
mod tests {
    use sandhill_proto::{
        GuidedAnalysis, GuidedStatus, GuidedStepId, QuickDeSettings, QuickNormalise, QuickSettings,
    };

    use super::*;
    use crate::quick::guided::reads;

    /// A Bulk ATAC-seq analysis whose peaks are found or not, with the
    /// region counts as its counts input or not.
    fn analysis(peaks: GuidedStatus, counts: bool) -> GuidedAnalysis {
        let inputs = if counts {
            serde_json::json!([{"role": "counts", "file": "results/peaks/region_counts.tsv",
                                "sha256": "", "source": "results/peaks/region_counts.tsv", "bytes": 0}])
        } else {
            serde_json::json!([])
        };
        let mut analysis: GuidedAnalysis = serde_json::from_value(serde_json::json!({
            "version": 1, "kind": "bulk-atacseq", "language": "r", "name": "ATAC",
            "inputs": inputs,
            "reads": {"selection": {"organism": "human", "samples": [], "sample_sheet": null},
                      "reference": null, "tools": [],
                      "counts": counts.then_some("results/peaks/region_counts.tsv")},
            "steps": [{"id": "reads", "status": "done"}]
        }))
        .unwrap();
        analysis.add_missing_steps();
        step_mut(&mut analysis, GuidedStepId::FindPeaks)
            .unwrap()
            .status = peaks;
        analysis
    }

    #[test]
    fn the_steps_after_the_peaks_wait_for_the_region_counts() {
        let waiting = analysis(GuidedStatus::NotRun, false);
        assert!(!reads::counted(&waiting));
        assert!(reads::waits_for_counts(&waiting, GuidedStepId::Samples));
        assert!(reads::waits_for_counts(&waiting, GuidedStepId::Motifs));
        assert!(
            !reads::waits_for_counts(&waiting, GuidedStepId::ReadQuality),
            "Read quality reads the run's own measurements"
        );
        let one_sample = analysis(GuidedStatus::Done, false);
        assert!(!reads::counted(&one_sample), "no consensus counts");
        for peaks in [GuidedStatus::Done, GuidedStatus::Warning] {
            let counted = analysis(peaks, true);
            assert!(reads::counted(&counted));
            assert!(!reads::waits_for_counts(&counted, GuidedStepId::Samples));
        }
    }

    #[test]
    fn regions_are_said_as_regions_and_need_the_step_before() {
        let mut analysis = analysis(GuidedStatus::Done, true);
        assert_eq!(
            GuidedStepId::Changed.label_in(analysis.kind),
            "Find changed regions"
        );
        assert_eq!(
            problem(&analysis, GuidedStepId::Changed),
            Some(
                "Run Nearby genes first: Find changed regions labels regions by their nearest gene."
            )
        );
        assert_eq!(
            problem(&analysis, GuidedStepId::Motifs),
            Some("Find changed regions first.")
        );
        step_mut(&mut analysis, GuidedStepId::NearbyGenes)
            .unwrap()
            .status = GuidedStatus::Done;
        step_mut(&mut analysis, GuidedStepId::Changed)
            .unwrap()
            .status = GuidedStatus::Done;
        assert_eq!(problem(&analysis, GuidedStepId::Changed), None);
        assert_eq!(problem(&analysis, GuidedStepId::Motifs), None);

        let changed = step(&analysis, GuidedStepId::Changed).unwrap();
        assert_eq!(
            summary(changed, "24,316 changed genes".into()),
            "24,316 changed regions"
        );
        assert_eq!(
            summary(changed, "1 changed gene".into()),
            "1 changed region"
        );
        let nearby = step(&analysis, GuidedStepId::NearbyGenes).unwrap();
        assert_eq!(
            summary(
                nearby,
                "182,406 regions near 19,288 genes; 21% at promoters.".into()
            ),
            "182,406 regions near 19,288 genes"
        );
        assert_eq!(
            run_label(GuidedStepId::Motifs, false),
            Some("Download and Find Motifs")
        );
        assert_eq!(
            run_label(GuidedStepId::Changed, false),
            Some("Find Changed Regions")
        );
    }

    /// ChIP-seq says peaks, gained and lost, in every word of its steps
    /// (`docs/design/chip-cut-plan.md`, section 10, question 10); Bulk
    /// ATAC-seq keeps its own.
    #[test]
    fn chipseq_says_peaks_gained_and_lost_never_open_regions() {
        let atac_words = [
            "open region",
            "Open region",
            "opened",
            "Opened",
            "closed",
            "Closed",
            "open DNA",
            "accessib",
            "usable fragments",
        ];
        let mut chip = Vec::new();
        let mut atac = Vec::new();
        for id in GuidedKind::ChipCut.steps() {
            for (kind, said) in [
                (GuidedKind::ChipCut, &mut chip),
                (GuidedKind::BulkAtacseq, &mut atac),
            ] {
                said.extend(purpose(kind, *id).map(str::to_owned));
                said.extend(explanation(kind, *id).map(str::to_owned));
                said.extend(look_at(kind, *id).map(str::to_owned));
                if let Some((plots, tables)) = outputs(kind, *id) {
                    for (name, line) in plots.iter().chain(tables.iter()) {
                        said.push(format!("{name}: {line}"));
                    }
                }
            }
        }
        for text in &chip {
            for word in atac_words {
                assert!(!text.contains(word), "{word:?} in {text:?}");
            }
        }
        let chip_text = chip.join(" ");
        for word in ["peak", "gained", "lost", "usable reads"] {
            assert!(chip_text.contains(word), "{word}");
        }
        let atac_text = atac.join(" ");
        for word in ["opened", "closed", "usable fragments", "open regions"] {
            assert!(atac_text.contains(word), "ATAC-seq keeps {word}");
        }
        let words = GuidedKind::ChipCut.region_words();
        assert_eq!((words.up_title(), words.down_title()), ("Gained", "Lost"));
        assert_eq!(GuidedKind::BulkAtacseq.region_words().up(), "opened");
    }

    /// A whole cloud of gained peaks can be the result (Juanjose,
    /// 2026-12-09, Q1168): LNCaP's androgen receptor gained 77,388 peaks.
    #[test]
    fn chipseqs_advice_says_a_gaining_cloud_can_be_the_result() {
        let chip = look_at(GuidedKind::ChipCut, GuidedStepId::Changed).unwrap();
        assert!(chip.contains("a whole cloud of peaks lifted above zero can be the result itself"));
        assert!(chip.contains("as androgen brings its receptor"));
        let atac = look_at(GuidedKind::BulkAtacseq, GuidedStepId::Changed).unwrap();
        assert!(atac.contains("most regions should sit on the zero line"));
    }

    /// ChIP-seq's requests tell R to say peaks; ATAC-seq's carry no new
    /// key, so their requests stay as they were.
    /// An analysis of `kind` whose two kept samples are paired-end or not.
    fn with_reads(kind: &str, paired: bool) -> GuidedAnalysis {
        let lane = |name: &str| {
            let read = |n: u8| serde_json::json!({"path": format!("/reads/{name}_R{n}.fastq.gz"), "bytes": 1});
            serde_json::json!({"lane": "1", "read1": read(1),
                               "read2": if paired { read(2) } else { serde_json::Value::Null }})
        };
        let samples: Vec<_> = ["R1881_AR_rep1", "Vehicle_AR_rep1"]
            .iter()
            .map(|name| serde_json::json!({"name": name, "included": true, "lanes": [lane(name)]}))
            .collect();
        serde_json::from_value(serde_json::json!({
            "version": 1, "kind": kind, "language": "r", "name": "AR",
            "inputs": [],
            "reads": {"selection": {"organism": "human", "samples": samples, "sample_sheet": null},
                      "reference": null, "tools": [], "counts": null},
            "steps": []
        }))
        .unwrap()
    }

    /// Paired-end ChIP-seq is normalised by usable fragments, in the step's
    /// line and its request (as Read quality says them).
    #[test]
    fn paired_end_chipseq_is_normalised_by_usable_fragments() {
        let paired = with_reads("chip-cut", true);
        assert!(
            normalise_line(QuickNormalise::Library, &paired)
                .starts_with("Normalised by each sample’s usable fragments")
        );
        let single = with_reads("chip-cut", false);
        assert!(
            normalise_line(QuickNormalise::Library, &single)
                .starts_with("Normalised by each sample’s usable reads")
        );
        let mut changed: QuickDeSettings = serde_json::from_value(serde_json::json!({
            "method": "deseq2",
            "design": {"formula": "~ Group", "factors": []},
            "gene": "region_id", "samples": [], "outputs": [],
            "normalized": "normalized", "directory": "results"
        }))
        .unwrap();
        changed_settings(&mut changed, QuickNormalise::Library, true, &paired);
        assert!(changed.chip && changed.fragments);
        changed_settings(&mut changed, QuickNormalise::Library, true, &single);
        assert!(changed.chip && !changed.fragments);
    }

    /// CUT&RUN with or without E. coli DNA named in Your reads.
    fn cut_and_run(spike: bool) -> GuidedAnalysis {
        let mut analysis = with_reads("chip-cut", true);
        analysis.reads.as_mut().unwrap().atac = Some(
            serde_json::from_value(serde_json::json!({
                "assignments": [],
                "needs_confirmation": false,
                "chip": {"method": "cut-run", "antibody": "AR", "target": "factor",
                         "spike_in": if spike { "e-coli" } else { "none" }}
            }))
            .unwrap(),
        );
        analysis
    }

    /// Q1218: with E. coli DNA named, Find changed regions starts on the
    /// spike-in and keeps whatever is chosen; without it the spike-in is
    /// never used, whatever an older choice says.
    /// Find changed run with `changed` regions or genes past the cutoffs,
    /// the steps of its kind added.
    fn changed_with(mut analysis: GuidedAnalysis, up: u64, down: u64) -> GuidedAnalysis {
        analysis.add_missing_steps();
        for step in &mut analysis.steps {
            if step.id == GuidedStepId::Changed {
                step.status = GuidedStatus::Done;
                step.facts = serde_json::json!({"comparisons": [
                    {"table": "changed", "counts": {"tested": 449_615, "up": up, "down": down}}
                ]});
            }
        }
        analysis
    }

    /// Nothing past the cutoffs (Q1228, Q1231): the drawn line, with the
    /// cutoffs the run used, and the footer's words.
    #[test]
    fn nothing_changed_says_why_and_is_ready_to_continue() {
        use crate::quick::guided::{nothing_changed_footer, nothing_changed_line};
        let cutoffs = sandhill_proto::QuickCutoffs {
            padj: 0.05,
            lfc: 1.0,
        };
        assert_eq!(
            nothing_changed_line(cutoffs, false, true),
            "No region passed the cutoffs (adjusted p below 0.05 and more than 2-fold), so the heat map and the changed regions’ signal have nothing to show. Change… can loosen the cutoffs."
        );
        assert_eq!(
            nothing_changed_line(cutoffs, false, false),
            "No gene passed the cutoffs (adjusted p below 0.05 and more than 2-fold), so the heat map has nothing to show. Change… can loosen the cutoffs."
        );
        assert!(nothing_changed_line(cutoffs, true, true).contains("(adjusted p below 0.05)"));
        let none = changed_with(cut_and_run(false), 0, 0);
        assert_eq!(none.changed_count(), Some(0));
        // The third card, as drawn: how many were tested.
        let step = none
            .steps
            .iter()
            .find(|s| s.id == GuidedStepId::Changed)
            .unwrap();
        assert_eq!(
            crate::quick::guided::bulk_tested(step, "changed"),
            Some(449_615)
        );
        assert_eq!(
            nothing_changed_footer(&none),
            Some("0 changed regions. Ready to continue.")
        );
        assert_eq!(
            nothing_changed_footer(&changed_with(cut_and_run(false), 3, 0)),
            None
        );
        let mut rna: GuidedAnalysis = serde_json::from_value(serde_json::json!({
            "version": 1, "kind": "bulk-rnaseq", "language": "r", "name": "RNA",
            "inputs": [], "steps": []
        }))
        .unwrap();
        rna = changed_with(rna, 0, 0);
        assert_eq!(
            nothing_changed_footer(&rna),
            Some("0 changed genes. Ready to continue.")
        );
        // The step list says it as for any count.
        let changed = rna
            .steps
            .iter()
            .find(|s| s.id == GuidedStepId::Changed)
            .unwrap();
        assert_eq!(
            summary(
                changed,
                crate::quick::guided::step_summary(changed, None, "compare")
            ),
            "0 changed regions"
        );
    }

    /// Fewer than 10 changed (Q1232): Pathways is skipped, said in the
    /// rail, passed over on the way to the Report and in the step that
    /// opens; a press still opens it; run, or run as GSEA, it isn't.
    #[test]
    fn pathways_is_passed_over_with_fewer_than_ten_changed() {
        use crate::quick::guided::{next_step, open_step, pathways_passed_over};
        let none = changed_with(cut_and_run(false), 0, 0);
        assert_eq!(none.pathways_skipped(), Some("Skipped: no changed regions"));
        assert!(pathways_passed_over(&none, GuidedStepId::Pathways));
        assert_eq!(
            changed_with(cut_and_run(false), 6, 3).pathways_skipped(),
            Some("Skipped: fewer than 10 changed regions")
        );
        assert_eq!(
            changed_with(cut_and_run(false), 6, 4).pathways_skipped(),
            None
        );
        assert_eq!(
            next_step(&none, GuidedStepId::Motifs),
            Some(GuidedStepId::Report)
        );
        assert_eq!(
            open_step(&none, Some(GuidedStepId::Pathways)),
            Some(GuidedStepId::Pathways),
            "a press opens it"
        );
        let mut later = none.clone();
        for step in &mut later.steps {
            if !matches!(step.id, GuidedStepId::Pathways | GuidedStepId::Report) {
                step.status = GuidedStatus::Done;
            }
        }
        assert_eq!(open_step(&later, None), Some(GuidedStepId::Report));
        let mut ran = none.clone();
        for step in &mut ran.steps {
            if step.id == GuidedStepId::Pathways {
                step.status = GuidedStatus::Done;
            }
        }
        assert_eq!(ran.pathways_skipped(), None, "run anyway, it shows");
        // Bulk RNA-seq run as GSEA ranks every gene: never skipped.
        let mut rna: GuidedAnalysis = serde_json::from_value(serde_json::json!({
            "version": 1, "kind": "bulk-rnaseq", "language": "r", "name": "RNA",
            "inputs": [], "steps": []
        }))
        .unwrap();
        rna = changed_with(rna, 0, 0);
        assert_eq!(rna.pathways_skipped(), Some("Skipped: no changed genes"));
        let gsea = sandhill_proto::QuickRequest::Enrich {
            table: "changed".into(),
            settings: Box::new(sandhill_proto::QuickEnrichSettings {
                gene: "gene".into(),
                ids: sandhill_proto::GeneIds::Symbol,
                organism: "human".into(),
                fc: "log2FoldChange".into(),
                padj: "padj".into(),
                pvalue: Some("pvalue".into()),
                cutoffs: sandhill_proto::QuickCutoffs::default(),
                choices: sandhill_proto::QuickEnrichChoices {
                    method: sandhill_proto::QuickEnrichMethod::Fgsea,
                    ..sandhill_proto::QuickEnrichChoices::default()
                },
                comparison: None,
                object: "de_gsea".into(),
                tables: vec!["de_gsea_terms".into()],
                directory: "results".into(),
                regions: None,
            }),
        };
        for step in &mut rna.steps {
            if step.id == GuidedStepId::Pathways {
                step.status = GuidedStatus::OutOfDate;
                step.requests = vec![gsea.clone()];
            }
        }
        assert_eq!(rna.pathways_skipped(), None);
    }

    /// Motifs with fewer than 10 changed compared only with the genome
    /// (Q1232): the rail says so, and its page has the drawn line.
    #[test]
    fn motifs_against_the_genome_only_says_so() {
        let mut analysis = changed_with(cut_and_run(false), 0, 0);
        let motifs = analysis
            .steps
            .iter_mut()
            .find(|s| s.id == GuidedStepId::Motifs)
            .unwrap();
        motifs.status = GuidedStatus::Done;
        motifs.facts = serde_json::json!({"comparisons": [{"genome_only": true, "changed": 0}]});
        let motifs = motifs.clone();
        assert!(genome_only(&motifs));
        assert_eq!(
            summary(&motifs, "anything".into()),
            "against the genome only"
        );
        assert!(genome_only_line(true).ends_with("the factor’s own motif should be near the top."));
        assert!(!genome_only_look_at(GuidedKind::ChipCut).contains("heatmap"));
        assert!(!genome_only_line(false).contains("factor"));
    }

    /// The methods card's citations: CUT&RUN's own tools, not ChIP-seq's
    /// (seen on LNCaP's androgen receptor run, phase 4).
    #[test]
    fn cut_and_run_cites_its_own_tools() {
        let tools = crate::quick::guided::view::peak_tools(&cut_and_run(false));
        for name in ["nf-core/cutandrun", "Bowtie2", "SEACR"] {
            assert!(tools.contains(&name), "{name} in {tools:?}");
        }
        for name in [
            "nf-core/chipseq",
            "BWA",
            "MACS3",
            "phantompeakqualtools",
            "ENCODE",
        ] {
            assert!(!tools.contains(&name), "{name} in {tools:?}");
        }
        let chipseq = crate::quick::guided::view::peak_tools(&with_reads("chip-cut", true));
        assert!(chipseq.contains(&"nf-core/chipseq") && chipseq.contains(&"MACS3"));
    }

    #[test]
    fn the_spike_in_is_the_default_only_where_it_was_named() {
        let spiked = cut_and_run(true);
        let plain = cut_and_run(false);
        let chipseq = with_reads("chip-cut", true);
        assert_eq!(normalise(None, &spiked), QuickNormalise::Spike);
        assert_eq!(
            normalise(Some(QuickNormalise::Library), &spiked),
            QuickNormalise::Library
        );
        assert_eq!(
            normalise(Some(QuickNormalise::Regions), &spiked),
            QuickNormalise::Regions
        );
        assert_eq!(normalise(None, &plain), QuickNormalise::Library);
        assert_eq!(
            normalise(Some(QuickNormalise::Spike), &plain),
            QuickNormalise::Library
        );
        assert_eq!(normalise(None, &chipseq), QuickNormalise::Library);
        assert!(
            normalise_line(QuickNormalise::Spike, &spiked)
                .starts_with("Normalised by each sample’s E. coli spike-in read pairs")
        );
        // No IgG: no line about controls.
        assert_eq!(
            normalise_line(QuickNormalise::Library, &plain),
            "Normalised by each sample’s usable fragments, DiffBind’s default."
        );
        let mut changed: QuickDeSettings = serde_json::from_value(serde_json::json!({
            "method": "deseq2",
            "design": {"formula": "~ Group", "factors": []},
            "gene": "region_id", "samples": [], "outputs": [],
            "normalized": "normalized", "directory": "results"
        }))
        .unwrap();
        changed_settings(&mut changed, normalise(None, &spiked), true, &spiked);
        assert_eq!(changed.normalise, Some(QuickNormalise::Spike));
        assert_eq!(
            serde_json::to_value(QuickNormalise::Spike).unwrap(),
            serde_json::json!("spike")
        );
    }

    #[test]
    fn chipseq_requests_carry_the_chip_words_and_atacs_stay_the_same() {
        let mut chip = QuickSettings::default();
        quality_settings(&mut chip, &with_reads("chip-cut", false));
        assert!(chip.chip && chip.regions && !chip.fragments);
        // Paired-end ChIP-seq's chart says usable fragments, as Read
        // quality and the methods do.
        let mut pairs = QuickSettings::default();
        quality_settings(&mut pairs, &with_reads("chip-cut", true));
        assert!(pairs.fragments);
        let mut atac = QuickSettings::default();
        quality_settings(&mut atac, &with_reads("bulk-atacseq", true));
        assert!(!atac.chip && !atac.fragments);
        let json = serde_json::to_value(&atac).unwrap();
        assert!(
            json.get("chip").is_none() && json.get("fragments").is_none(),
            "{json}"
        );
        let mut plot = QuickSettings::default();
        plot_settings(&mut plot, true, GuidedKind::ChipCut);
        assert!(plot.chip);
    }

    #[test]
    fn region_requests_read_the_usable_fragments_and_nearby_genes() {
        let mut quality = QuickSettings::default();
        quality_settings(&mut quality, &with_reads("bulk-atacseq", true));
        assert_eq!(
            quality.library_sizes.as_deref(),
            Some(sandhill_proto::ATAC_LIBRARY_SIZES)
        );
        assert!(quality.regions);

        let mut changed: QuickDeSettings = serde_json::from_value(serde_json::json!({
            "method": "deseq2",
            "design": {"formula": "~ Group", "factors": []},
            "gene": "region_id", "samples": [], "outputs": [],
            "normalized": "normalized", "directory": "results"
        }))
        .unwrap();
        changed_settings(
            &mut changed,
            QuickNormalise::Regions,
            false,
            &with_reads("bulk-atacseq", true),
        );
        assert_eq!(changed.normalise, Some(QuickNormalise::Regions));
        assert_eq!(changed.annotation_file, None, "no nearest genes yet");
        assert_eq!(changed.label, None);
        changed_settings(
            &mut changed,
            QuickNormalise::Library,
            true,
            &with_reads("bulk-atacseq", true),
        );
        assert!(!changed.fragments);
        assert_eq!(changed.annotation_file.as_deref(), Some(NEARBY_FILE));
        assert_eq!(changed.label.as_deref(), Some(NEAREST_GENE));

        let mut plot = QuickSettings::default();
        plot_settings(&mut plot, true, GuidedKind::BulkAtacseq);
        assert!(plot.regions);
        assert_eq!(plot.label.as_deref(), Some(NEAREST_GENE));
    }
}
