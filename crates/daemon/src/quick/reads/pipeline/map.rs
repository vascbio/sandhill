//! The metro map's stations for a run (`docs/design/metro-map-plan.md`,
//! sections 3 and 6; phase 1): nf-core's map file read once, Sandhill's
//! table of the default route (the stations it stops at or passes, the
//! helper steps that join a station, reference preparation, which has no
//! station), and each station's state folded from the run's tasks.
//!
//! The map file (`assets/quick/metro/`) is made by
//! `tools/metro-map/convert.py` from the pinned release's own map; its
//! `NOTICE` says how. A step belongs to a station when its full name ends
//! with `:` and one of the station's endings and the scope stands at its
//! start or after a colon before that (the file's `rule`).

use std::collections::BTreeMap;
use std::sync::LazyLock;

use sandhill_proto::{
    PipelineMap, PipelineStation, PipelineStationDetail, PipelineStationRoute as Route,
    PipelineStationRow, PipelineStationRowState as Row, PipelineStationState as State,
    PipelineStepState, PipelineStudyStep, PipelineUnplaced,
};
use serde::Deserialize;

use super::SheetSample;
use super::events::{Progress, Task, TaskState};

/// The part of a map file the daemon reads.
#[derive(Debug, Deserialize)]
pub(crate) struct MetroMap {
    pub pipeline: String,
    pub release: String,
    pub commit: String,
    pub scope: String,
    pub stations: Vec<MapStation>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct MapStation {
    pub id: String,
    /// The endings of the steps that belong here (none for a file mark).
    #[serde(default)]
    pub steps: Vec<String>,
}

/// A pipeline's map and Sandhill's table for it: the lines a default run
/// takes and their stations, the stations of the whole study, and where
/// the steps the map doesn't picture go.
pub(crate) struct Table {
    pub map: &'static LazyLock<MetroMap>,
    /// The lines a default run takes, the samples' first.
    pub lines: &'static [Line],
    /// Stations with one task for the whole study, not one per sample.
    pub study: &'static [&'static str],
    /// A step's place, exactly as written after the scope.
    pub exact: &'static [(&'static str, &'static str)],
    /// Helper steps beside a pictured tool, by ending: each joins the
    /// station it serves (Q1094).
    pub helpers: &'static [(&'static str, &'static str)],
    /// Sorting, indexing and counting after a tool join that tool's
    /// station, by the subworkflow they run in.
    pub under: &'static [(&'static str, &'static str)],
    /// Reference preparation: no station; the setting-up lines say it
    /// (Q1094).
    pub reference: &'static [&'static str],
    /// The report's file mark and the MultiQC station it follows.
    pub report: Option<(&'static str, &'static str)>,
    /// The station that joins a sample's files from several lanes: a stop
    /// only when a sample has more than one (cat FASTQ, Q1121).
    pub joins_lanes: Option<&'static str>,
    /// The steps of a group (its replicates merged), by the start of a part
    /// of their name: their units are the groups.
    pub group_steps: &'static [&'static str],
    /// The steps, by ending, every unit runs at a station, handed out one
    /// after another: a unit is done there only once each has finished.
    pub needs: &'static [(&'static str, &'static [&'static str])],
    /// The run page's study rows read from the map: each row's stations and
    /// which of their units it covers, so the rows say what the map does.
    /// A row not listed keeps the rows' own rule.
    pub rows: &'static [(PipelineStudyStep, &'static [(&'static str, Part)])],
    /// Stations nf-core runs only when the sample sheet allows it (a step's
    /// `ext.when`): passed in a run whose sheet doesn't.
    pub when: &'static [(&'static str, When)],
}

/// What a sample sheet needs for nf-core to run a station's steps, read
/// for each antibody from its samples (not its controls) and their groups
/// (nf-core/chipseq's `conf/modules.config`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum When {
    /// More than one sample: `MACS3_CONSENSUS` runs when there is more
    /// than one group or a group with replicates, and featureCounts counts
    /// in the regions it makes.
    SeveralSamples,
    /// More than one group and a group with replicates (`DESEQ2_QC`).
    GroupsAndReplicates,
}

/// Which of a station's units a study row covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Part {
    /// Every unit the station serves.
    All,
    /// The merged groups' units only.
    Groups,
    /// The study's own step at a station of samples, when one ran there.
    Study,
}

/// What makes a unit done at a station: one of its own pictured steps
/// finished, where it has any (not only a helper before them), and each of
/// the steps the table says every unit runs there.
#[derive(Clone, Copy)]
struct Own {
    pictured: bool,
    needs: &'static [&'static str],
}

fn own_of(table: &Table, id: &str) -> Own {
    Own {
        pictured: table
            .map
            .stations
            .iter()
            .any(|s| s.id == id && !s.steps.is_empty()),
        needs: table
            .needs
            .iter()
            .find(|(s, _)| *s == id)
            .map_or(&[][..], |(_, needs)| needs),
    }
}

/// What makes `unit` done at station `id`: the station's own rule; but the
/// study's own step at a station of samples (the plot of every sample's
/// peaks at MACS3 and HOMER) is a helper there, with none of the station's
/// own steps, so it is done once its steps have finished. The real ChIP-seq
/// run's plots finished while their rows, and Making the report, said
/// waiting to the end.
fn own_for(table: &Table, id: &str, unit: &str) -> Own {
    if unit.is_empty() && !table.study.contains(&id) {
        Own {
            pictured: false,
            needs: &[],
        }
    } else {
        own_of(table, id)
    }
}

/// A line a default run takes: its stations in order, stopped at (true)
/// or passed because the run's settings skip them.
pub(crate) struct Line {
    pub id: &'static str,
    pub route: &'static [(&'static str, bool)],
    pub kind: LineKind,
}

/// Whose steps a line runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LineKind {
    /// Each sample's (a ChIP-seq sample's, not its control's).
    Samples,
    /// Each group's, its replicates merged: taken only when a group has
    /// more than one sample.
    Groups,
    /// Each control's (input DNA or IgG): taken when the run has one.
    Controls,
}

/// nf-core/rnaseq 3.28.0's map, pinned with the release.
pub(crate) static RNASEQ_MAP: LazyLock<MetroMap> = LazyLock::new(|| {
    serde_json::from_str(include_str!(
        "../../../../assets/quick/metro/nf-core-rnaseq.json"
    ))
    .expect("the map file reads")
});

/// nf-core/rnaseq: STAR then Salmon.
pub(crate) static RNASEQ: Table = Table {
    map: &RNASEQ_MAP,
    lines: &[Line {
        id: "star_salmon",
        route: RNASEQ_ROUTE,
        kind: LineKind::Samples,
    }],
    study: &[
        "tximport_ga",
        "summarized_exp_ga",
        "deseq2_pca",
        "multiqc_final",
        "tximport_pa",
        "summarized_exp_pa",
        "multiqc_quant",
        "multiqc_bowtie2",
    ],
    exact: &[
        // Indexes BAM files given as input: it stands in for alignment.
        ("SAMTOOLS_INDEX", "star"),
    ],
    helpers: &[
        // The file check lights the FASTQ mark at the line's start.
        ("FQ_LINT", "fastq_in"),
        ("FQ_LINT_AFTER_TRIMMING", "trimgalore"),
        ("FQ_LINT_AFTER_BBSPLIT", "bbsplit"),
        ("FQ_LINT_AFTER_RIBO_REMOVAL", "fastqc_filtered"),
        // The small sample taken to tell the strandedness.
        (
            "FASTQ_SUBSAMPLE_FQ_SALMON:FQ_SUBSAMPLE",
            "infer_strandedness",
        ),
        (
            "FASTQ_SUBSAMPLE_FQ_SALMON:SALMON_INDEX",
            "infer_strandedness",
        ),
        ("FASTQ_REMOVE_RRNA:SORTMERNA_INDEX", "sortmerna"),
        ("FASTQ_REMOVE_RRNA:BOWTIE2_BUILD", "bowtie2_rrna"),
        ("FASTQ_REMOVE_RRNA:SAMTOOLS_FASTQ_BOWTIE2", "bowtie2_rrna"),
        ("FASTQ_REMOVE_RRNA:SAMTOOLS_VIEW_BOWTIE2", "bowtie2_rrna"),
        ("FASTQ_REMOVE_RRNA:SEQKIT_REPLACE", "bowtie2_rrna"),
        ("FASTQ_REMOVE_RRNA:SEQKIT_REPLACE_U2T", "bowtie2_rrna"),
        ("FASTQ_REMOVE_RRNA:SEQKIT_STATS", "ribodetector"),
        ("BAM_QC_RNASEQ:SAMTOOLS_SORT_QUALIMAP", "qualimap"),
        ("BAM_QC_RNASEQ:CUSTOM_MULTIQCCUSTOMBIOTYPE", "featurecounts"),
        ("UCSC_BEDCLIP", "bedgraph"),
        (
            "QUANTIFY_BAM_SALMON:QUANT_TXIMPORT_SUMMARIZEDEXPERIMENT:CUSTOM_TX2GENE",
            "tximport_ga",
        ),
        (
            "QUANTIFY_RSEM:QUANT_TXIMPORT_SUMMARIZEDEXPERIMENT:CUSTOM_TX2GENE",
            "tximport_ga",
        ),
        (
            "QUANTIFY_PSEUDO_ALIGNMENT:QUANT_TXIMPORT_SUMMARIZEDEXPERIMENT:CUSTOM_TX2GENE",
            "tximport_pa",
        ),
        ("QUANTIFY_RSEM:CUSTOM_RSEMMERGECOUNTS", "rsem"),
        ("BRACKEN", "kraken2"),
        // RustQC stands in for RSeQC and its neighbours when asked for.
        ("RUSTQC", "rseqc"),
        // Fails the run at its end for samples that failed a chosen check.
        ("SAMPLE_CHECK_FAILED", "multiqc_final"),
    ],
    under: &[
        ("ALIGN_STAR", "star"),
        ("FASTQ_ALIGN_HISAT2", "hisat2_align"),
        ("ALIGN_BOWTIE2", "bowtie2_align"),
        ("BAM_DEDUP_UMI", "umi_tools_dedup"),
        ("BAM_MARKDUPLICATES_PICARD", "picard"),
        ("BAM_STRINGTIE_MERGE", "stringtie"),
    ],
    reference: &["PREPARE_GENOME_REFERENCES", "PREPARE_GENOME_INDICES"],
    report: Some(("report_final", "multiqc_final")),
    joins_lanes: Some("cat_fastq"),
    group_steps: &[],
    needs: &[],
    rows: &[],
    when: &[],
};

/// The default run's stations on nf-core/rnaseq's STAR and Salmon line, in
/// order: stopped at (true), or passed because nf-core's defaults skip them
/// (read in the release's `nextflow.config`: `with_umi = false`, `trimmer =
/// 'trimgalore'`, `skip_bbsplit = true`, `remove_ribo_rna = false`,
/// `skip_preseq = true`, `contaminant_screening = null`). Where the line
/// splits around skipped stations one branch is taken (RiboDetector's,
/// Kraken2's). cat FASTQ is decided by the sample sheet ([`route`]).
pub(crate) const RNASEQ_ROUTE: &[(&str, bool)] = &[
    ("fastq_in", true),
    ("cat_fastq", true),
    ("fastqc_raw", true),
    ("umi_tools_extract", false),
    ("trimgalore", true),
    ("fastqc_trimmed", false),
    ("bbsplit", false),
    ("ribodetector", false),
    ("fastqc_filtered", false),
    ("infer_strandedness", true),
    ("star", true),
    ("umi_tools_dedup", false),
    ("salmon_quant", true),
    ("tximport_ga", true),
    ("summarized_exp_ga", true),
    ("picard", true),
    ("bedtools", true),
    ("bedgraph", true),
    ("stringtie", true),
    ("rseqc", true),
    ("preseq", false),
    ("qualimap", true),
    ("dupradar", true),
    ("featurecounts", true),
    ("deseq2_pca", true),
    ("kraken2", false),
    ("multiqc_final", true),
    ("report_final", true),
];

/// nf-core/atacseq 2.2.0dev's map: Sandhill's own, laid out by nf-metro
/// (`tools/metro-map/nf-core-atacseq/`; phase 3), as nf-core ships none.
pub(crate) static ATACSEQ_MAP: LazyLock<MetroMap> = LazyLock::new(|| {
    serde_json::from_str(include_str!(
        "../../../../assets/quick/metro/nf-core-atacseq.json"
    ))
    .expect("the map file reads")
});

/// nf-core/atacseq with nf-core's defaults and narrow peaks: BWA, then each
/// sample's peaks, and each group's once its replicates are merged.
pub(crate) static ATACSEQ: Table = Table {
    map: &ATACSEQ_MAP,
    lines: &[
        Line {
            id: "samples",
            route: ATACSEQ_SAMPLES,
            kind: LineKind::Samples,
        },
        Line {
            id: "groups",
            route: ATACSEQ_GROUPS,
            kind: LineKind::Groups,
        },
    ],
    // The FASTQ mark lights when nf-core has checked the sample sheet, once
    // for the study.
    study: &[
        "fastq_in",
        "consensus",
        "featurecounts",
        "deseq2",
        "igv",
        "multiqc",
    ],
    exact: &[],
    helpers: &[
        // The sample sheet's check lights the FASTQ mark.
        ("INPUT_CHECK:SAMPLESHEET_CHECK", "fastq_in"),
        // Each sample's peaks: their share of reads, count and plots.
        ("FRIP_SCORE", "macs3"),
        ("MULTIQC_CUSTOM_PEAKS", "macs3"),
        ("PLOT_MACS3_QC", "macs3"),
        ("PLOT_HOMER_ANNOTATEPEAKS", "homer"),
        // The shared regions' own annotation.
        (
            "MERGED_LIBRARY_CONSENSUS_PEAKS:HOMER_ANNOTATEPEAKS",
            "consensus",
        ),
        (
            "MERGED_REPLICATE_CONSENSUS_PEAKS:HOMER_ANNOTATEPEAKS",
            "consensus",
        ),
        // ataqv's report for all the samples.
        ("MERGED_LIBRARY_ATAQV_MKARV", "ataqv"),
    ],
    under: &[
        ("FASTQ_FASTQC_UMITOOLS_TRIMGALORE", "trimgalore"),
        ("FASTQ_ALIGN_BWA", "bwa"),
        ("FASTQ_ALIGN_BOWTIE2", "bowtie2"),
        ("FASTQ_ALIGN_CHROMAP", "chromap"),
        ("ALIGN_STAR", "star"),
        ("MERGED_LIBRARY_MARKDUPLICATES_PICARD", "picard"),
        ("MERGED_LIBRARY_FILTER_BAM", "filtering"),
        ("MERGED_LIBRARY_BAM_SHIFT_READS", "filtering"),
        ("MERGED_REPLICATE_MARKDUPLICATES_PICARD", "merge_groups"),
        ("MERGED_REPLICATE_BAM_SHIFT_READS", "merge_groups"),
        ("MERGED_LIBRARY_BAM_TO_BIGWIG", "bigwig"),
        ("MERGED_REPLICATE_BAM_TO_BIGWIG", "bigwig"),
        ("MERGED_LIBRARY_BIGWIG_PLOT_DEEPTOOLS", "deeptools"),
        ("MERGED_LIBRARY_CALL_ANNOTATE_PEAKS", "macs3"),
        ("MERGED_REPLICATE_CALL_ANNOTATE_PEAKS", "macs3"),
        ("MERGED_LIBRARY_CONSENSUS_PEAKS", "consensus"),
        ("MERGED_REPLICATE_CONSENSUS_PEAKS", "consensus"),
    ],
    reference: &["PREPARE_GENOME"],
    report: Some(("report_final", "multiqc")),
    joins_lanes: None,
    group_steps: &["MERGED_REPLICATE_", "PICARD_MERGESAMFILES_REPLICATE"],
    // Steps a station runs one after another for each unit: deepTools draws
    // each sample's profile, heatmap and fingerprint, each when its input is
    // ready (the real run showed 3 of 4 done turn to 1); Picard and Merge
    // replicates join files, then mark copied reads; BWA's alignment is
    // sorted after it.
    needs: &[
        (
            "deeptools",
            &[
                "DEEPTOOLS_PLOTPROFILE",
                "DEEPTOOLS_PLOTHEATMAP",
                "MERGED_LIBRARY_DEEPTOOLS_PLOTFINGERPRINT",
            ],
        ),
        (
            "picard",
            &["MERGED_LIBRARY_MARKDUPLICATES_PICARD:PICARD_MARKDUPLICATES"],
        ),
        (
            "merge_groups",
            &["MERGED_REPLICATE_MARKDUPLICATES_PICARD:PICARD_MARKDUPLICATES"],
        ),
        (
            "bwa",
            &["FASTQ_ALIGN_BWA:BAM_SORT_STATS_SAMTOOLS:SAMTOOLS_SORT"],
        ),
    ],
    // The rows' steps, as the rows have always grouped them (atac.rs's
    // classify), read from the map's units: the real run's rows said
    // "Consensus regions and counts: Done" while the map said Shared regions
    // 1 of 2.
    rows: &[
        (PipelineStudyStep::GroupTracks, &[("bigwig", Part::Groups)]),
        (
            PipelineStudyStep::ConsensusRegions,
            &[("consensus", Part::All), ("featurecounts", Part::All)],
        ),
        (
            PipelineStudyStep::ComparingSamples,
            &[
                ("merge_groups", Part::All),
                ("macs3", Part::Groups),
                ("homer", Part::Groups),
                ("deseq2", Part::All),
            ],
        ),
        (
            PipelineStudyStep::MakingReport,
            &[
                ("igv", Part::All),
                ("multiqc", Part::All),
                ("macs3", Part::Study),
                ("homer", Part::Study),
                ("ataqv", Part::Study),
            ],
        ),
    ],
    when: &[],
};

/// The samples' line on nf-core/atacseq's defaults (read in the release's
/// `nextflow.config`: `aligner = 'bwa'`, `skip_preseq = true`,
/// `shift_reads = false`, every other step on).
pub(crate) const ATACSEQ_SAMPLES: &[(&str, bool)] = &[
    ("fastq_in", true),
    ("fastqc", true),
    ("trimgalore", true),
    ("bwa", true),
    ("picard", true),
    ("filtering", true),
    ("picard_metrics", true),
    ("preseq", false),
    ("bigwig", true),
    ("deeptools", true),
    ("macs3", true),
    ("homer", true),
    ("ataqv", true),
    ("consensus", true),
    ("featurecounts", true),
    ("deseq2", true),
    ("igv", true),
    ("multiqc", true),
    ("report_final", true),
];

/// The groups' line (`skip_merge_replicates = false`): nf-core merges the
/// replicates of each group that has more than one, then makes the group's
/// track and peaks; it passes Filtering, where it starts, and deepTools.
pub(crate) const ATACSEQ_GROUPS: &[(&str, bool)] = &[
    ("filtering", false),
    ("merge_groups", true),
    ("bigwig", true),
    ("deeptools", false),
    ("macs3", true),
    ("homer", true),
    ("consensus", true),
    ("featurecounts", true),
    ("deseq2", true),
];

pub(crate) static CHIPSEQ_MAP: LazyLock<MetroMap> = LazyLock::new(|| {
    serde_json::from_str(include_str!(
        "../../../../assets/quick/metro/nf-core-chipseq.json"
    ))
    .expect("the map file reads")
});

/// nf-core/chipseq with Sandhill's settings (`files::chip_params`): BWA,
/// each sample's and each control's alignment, tracks and cross-correlation,
/// then each sample's peaks against its control, and the antibody's shared
/// regions. Sandhill keeps one antibody to an analysis, so the stations
/// after the peaks run once for the study.
pub(crate) static CHIPSEQ: Table = Table {
    map: &CHIPSEQ_MAP,
    lines: &[
        Line {
            id: "samples",
            route: CHIPSEQ_SAMPLES,
            kind: LineKind::Samples,
        },
        Line {
            id: "controls",
            route: CHIPSEQ_CONTROLS,
            kind: LineKind::Controls,
        },
    ],
    // The FASTQ mark lights when nf-core has checked the sample sheet, once
    // for the study; the antibody's shared regions, their counts and
    // DESeq2's check run once (tagged with the antibody).
    study: &[
        "fastq_in",
        "consensus",
        "featurecounts",
        "deseq2",
        "igv",
        "multiqc",
    ],
    exact: &[],
    helpers: &[
        ("INPUT_CHECK:SAMPLESHEET_CHECK", "fastq_in"),
        // Each sample's peaks: their share of reads, count and plots.
        ("FRIP_SCORE", "macs3"),
        ("MULTIQC_CUSTOM_PEAKS", "macs3"),
        ("PLOT_MACS3_QC", "macs3"),
        ("PLOT_HOMER_ANNOTATEPEAKS", "homer"),
        // The shared regions' own annotation and their table of who shares
        // each.
        (
            "BED_CONSENSUS_QUANTIFY_QC_BEDTOOLS_FEATURECOUNTS_DESEQ2:HOMER_ANNOTATEPEAKS",
            "consensus",
        ),
        ("ANNOTATE_BOOLEAN_PEAKS", "consensus"),
        // The cross-correlation's numbers for MultiQC.
        ("MULTIQC_CUSTOM_PHANTOMPEAKQUALTOOLS", "crosscorrelation"),
    ],
    under: &[
        ("FASTQ_FASTQC_UMITOOLS_TRIMGALORE", "trimgalore"),
        ("FASTQ_ALIGN_BWA", "bwa"),
        ("FASTQ_ALIGN_BOWTIE2", "bowtie2"),
        ("FASTQ_ALIGN_CHROMAP", "chromap"),
        ("ALIGN_STAR", "star"),
        ("BAM_MARKDUPLICATES_PICARD", "picard"),
        ("BAM_FILTER_BAMTOOLS", "filtering"),
        ("BAM_BEDGRAPH_BIGWIG_BEDTOOLS_UCSC", "bigwig"),
        ("BAM_PEAKS_CALL_QC_ANNOTATE_MACS3_HOMER", "macs3"),
        (
            "BED_CONSENSUS_QUANTIFY_QC_BEDTOOLS_FEATURECOUNTS_DESEQ2",
            "consensus",
        ),
    ],
    reference: &["PREPARE_GENOME"],
    report: Some(("report_final", "multiqc")),
    joins_lanes: None,
    group_steps: &[],
    // As on the ATAC map: Picard joins a sample's files, then marks copied
    // reads; BWA's alignment is sorted after it; Filtering ends by indexing
    // the filtered file (single-end reads straight after the filter,
    // paired-end ones after leaving out orphans and sorting).
    needs: &[
        (
            "picard",
            &["BAM_MARKDUPLICATES_PICARD:PICARD_MARKDUPLICATES"],
        ),
        (
            "bwa",
            &["FASTQ_ALIGN_BWA:BAM_SORT_STATS_SAMTOOLS:SAMTOOLS_SORT"],
        ),
        ("filtering", &["SAMTOOLS_INDEX"]),
    ],
    // The rows' steps, as chip.rs's classify groups them.
    rows: &[
        (
            PipelineStudyStep::ConsensusRegions,
            &[("consensus", Part::All), ("featurecounts", Part::All)],
        ),
        (
            PipelineStudyStep::ComparingSamples,
            &[("deseq2", Part::All)],
        ),
        (
            PipelineStudyStep::MakingReport,
            &[
                ("igv", Part::All),
                ("multiqc", Part::All),
                ("macs3", Part::Study),
                ("homer", Part::Study),
            ],
        ),
    ],
    when: &[
        ("consensus", When::SeveralSamples),
        ("featurecounts", When::SeveralSamples),
        ("deseq2", When::GroupsAndReplicates),
    ],
};

/// The samples' line with Sandhill's settings (nf-core's defaults, read in
/// the release's `nextflow.config`: `aligner = 'bwa'`, `skip_preseq =
/// true`; and Sandhill's `skip_plot_profile: true`, so deepTools draws only
/// each sample's fingerprint against its control).
pub(crate) const CHIPSEQ_SAMPLES: &[(&str, bool)] = &[
    ("fastq_in", true),
    ("fastqc", true),
    ("trimgalore", true),
    ("bwa", true),
    ("picard", true),
    ("filtering", true),
    ("picard_metrics", true),
    ("preseq", false),
    ("bigwig", true),
    ("deeptools", true),
    ("crosscorrelation", true),
    ("macs3", true),
    ("homer", true),
    ("consensus", true),
    ("featurecounts", true),
    ("deseq2", true),
    ("igv", true),
    ("multiqc", true),
    ("report_final", true),
];

/// The controls' line: aligned, filtered, measured and made a track like a
/// sample; it passes deepTools (the fingerprint is the sample's, drawn with
/// its control) and ends at MACS3, which calls each sample's peaks against
/// its control.
pub(crate) const CHIPSEQ_CONTROLS: &[(&str, bool)] = &[
    ("fastq_in", true),
    ("fastqc", true),
    ("trimgalore", true),
    ("bwa", true),
    ("picard", true),
    ("filtering", true),
    ("picard_metrics", true),
    ("preseq", false),
    ("bigwig", true),
    ("deeptools", false),
    ("crosscorrelation", true),
    ("macs3", false),
];

/// Where a step goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place<'a> {
    Station(&'a str),
    Reference,
}

/// The file's own rule: `name` ends with `:ending`, and the scope followed
/// by `:` stands at its start or after a colon before that.
pub(crate) fn matches(scope: &str, name: &str, ending: &str) -> bool {
    let up = name.to_ascii_uppercase();
    let end = format!(":{}", ending.to_ascii_uppercase());
    if !up.ends_with(&end) {
        return false;
    }
    let head = &up[..up.len() - end.len() + 1];
    let scope = format!("{}:", scope.to_ascii_uppercase());
    head.starts_with(&scope) || head.contains(&format!(":{scope}"))
}

/// A default run stops at `id` on one of the table's lines.
fn stops(table: &Table, id: &str) -> bool {
    table
        .lines
        .iter()
        .any(|l| l.route.iter().any(|(r, stop)| *stop && *r == id))
}

/// Where a step of the run goes on `table`'s map, or nowhere.
pub(crate) fn place<'a>(table: &'a Table, name: &str) -> Option<Place<'a>> {
    let map: &'a MetroMap = table.map;
    let segments: Vec<&str> = name.split(':').collect();
    if segments.iter().any(|s| table.reference.contains(s)) {
        return Some(Place::Reference);
    }
    let station = |id: &str| {
        map.stations
            .iter()
            .find(|s| s.id == id)
            .map(|s| Place::Station(s.id.as_str()))
    };
    let tail = name
        .to_ascii_uppercase()
        .strip_prefix(&format!("{}:", map.scope.to_ascii_uppercase()))
        .map(str::to_owned);
    if let Some((_, id)) = table
        .exact
        .iter()
        .find(|(t, _)| tail.as_deref() == Some(*t))
    {
        return station(id);
    }
    if let Some((_, id)) = table
        .helpers
        .iter()
        .find(|(ending, _)| matches(&map.scope, name, ending))
    {
        return station(id);
    }
    let found: Vec<&MapStation> = map
        .stations
        .iter()
        .filter(|s| s.steps.iter().any(|e| matches(&map.scope, name, e)))
        .collect();
    // A step on several stations (MultiQC, drawn once for each family of
    // lines) goes to the one this run stops at.
    if let Some(s) = found.iter().find(|s| stops(table, &s.id)).or(found.first()) {
        return Some(Place::Station(s.id.as_str()));
    }
    table
        .under
        .iter()
        .find(|(segment, _)| segments.contains(segment))
        .and_then(|(_, id)| station(id))
}

/// What a map is made for: the run's active samples, and the stations its
/// settings make the groups' line pass (bigWig tracks after Continue
/// without the groups' tracks).
pub(crate) struct RunOf<'a> {
    pub samples: &'a [SheetSample],
    pub groups_pass: &'a [&'a str],
}

/// The groups of a run that have more than one sample, in the sheet's
/// order: nf-core's name for each (its sample sheet's sample column), and
/// the group's own name. nf-core merges these groups' replicates.
pub(crate) fn merged_groups(samples: &[SheetSample]) -> Vec<(String, String)> {
    let mut seen: Vec<(String, String, usize)> = Vec::new();
    for row in samples.iter().filter_map(|s| s.atac.as_ref()) {
        match seen.iter_mut().find(|g| g.0 == row.pipeline_group) {
            Some(g) => g.2 += 1,
            None => seen.push((row.pipeline_group.clone(), row.assignment.group.clone(), 1)),
        }
    }
    seen.into_iter()
        .filter(|g| g.2 > 1)
        .map(|(id, name, _)| (id, name))
        .collect()
}

/// The table's lines this run takes: the groups' only when nf-core merges
/// a group's replicates, the controls' only when the run has a control.
fn taken<'a>(
    table: &'a Table,
    samples: &[SheetSample],
    groups: &[(String, String)],
) -> Vec<&'a Line> {
    let controls = samples.iter().any(is_control);
    table
        .lines
        .iter()
        .filter(|l| match l.kind {
            LineKind::Samples => true,
            LineKind::Groups => !groups.is_empty(),
            LineKind::Controls => controls,
        })
        .collect()
}

/// A ChIP-seq control (input DNA or IgG), by Sandhill's own sheet.
fn is_control(sample: &SheetSample) -> bool {
    sample
        .atac
        .as_ref()
        .is_some_and(|row| row.assignment.is_control())
}

/// Whether nf-core runs station `id`'s steps for this sheet (`table.when`):
/// for some antibody, its samples (not its controls) by nf-core's group.
fn held(table: &Table, id: &str, samples: &[SheetSample]) -> bool {
    let Some((_, when)) = table.when.iter().find(|(s, _)| *s == id) else {
        return true;
    };
    let mut by: BTreeMap<&str, BTreeMap<&str, usize>> = BTreeMap::new();
    for row in samples
        .iter()
        .filter(|s| !is_control(s))
        .filter_map(|s| s.atac.as_ref())
    {
        *by.entry(row.assignment.antibody.as_deref().unwrap_or_default())
            .or_default()
            .entry(row.pipeline_group.as_str())
            .or_default() += 1;
    }
    by.values().any(|groups| {
        let several_groups = groups.len() > 1;
        let replicates = groups.values().any(|n| *n > 1);
        match when {
            When::SeveralSamples => several_groups || replicates,
            When::GroupsAndReplicates => several_groups && replicates,
        }
    })
}

/// Each station's part in this run: stopped at or passed on a line it
/// takes, else another line's. The station that joins lanes is a stop only
/// when a sample has more than one file for a read, as Sandhill's own sheet
/// says (Q1121).
pub(crate) fn route<'a>(table: &'a Table, samples: &[SheetSample]) -> Vec<(&'a str, Route)> {
    let joins = samples.iter().any(|s| s.lanes.len() > 1);
    let lines = taken(table, samples, &merged_groups(samples));
    table
        .map
        .stations
        .iter()
        .map(|s| {
            let id = s.id.as_str();
            let on: Vec<bool> = lines
                .iter()
                .filter_map(|l| {
                    l.route
                        .iter()
                        .find(|(r, _)| *r == id)
                        .map(|(_, stop)| *stop)
                })
                .collect();
            let part = if on.contains(&true) {
                if (table.joins_lanes == Some(id) && !joins) || !held(table, id, samples) {
                    Route::Pass
                } else {
                    Route::Stop
                }
            } else if on.is_empty() {
                Route::Off
            } else {
                Route::Pass
            };
            (id, part)
        })
        .collect()
}

/// A station's tasks by unit (a sample, a group, or "" for the study's),
/// each with whether it is the station's own pictured step.
type ByUnit<'a> = BTreeMap<String, Vec<(&'a Task, bool)>>;

fn finished(task: &Task) -> bool {
    matches!(task.state, TaskState::Completed | TaskState::Cached)
}

fn failed_for_good(task: &Task) -> bool {
    task.state == TaskState::Failed && !task.retried
}

/// The unit of a study station's steps run for the merged groups, beside
/// the study's own (""): nf-core/atacseq makes the shared regions, their
/// counts and DESeq2's check once for the samples and once for the groups.
pub(crate) const THE_GROUPS: &str = "The groups";

/// Who a task at station `id` ran for: the group its tag names, for a
/// group's step (or, at a study station, the groups together); else the
/// sample (`sample_for_tag`); else "" (the study).
fn unit_of(
    table: &Table,
    id: &str,
    task: &Task,
    sample_for_tag: &impl Fn(&str) -> Option<String>,
    groups: &[(String, String)],
) -> String {
    let tag = task.tag.as_deref().map(str::trim);
    let group_step = task
        .process
        .split(':')
        .any(|part| table.group_steps.iter().any(|g| part.starts_with(g)));
    if group_step {
        if table.study.contains(&id) {
            return THE_GROUPS.to_owned();
        }
        return tag
            .and_then(|t| groups.iter().find(|(gid, _)| gid == t))
            .map(|(_, name)| name.clone())
            .unwrap_or_default();
    }
    tag.and_then(sample_for_tag).unwrap_or_default()
}

/// The stations of a run, from its tasks: `samples` are the run's active
/// samples, `sample_for_tag` names the sample a task's tag belongs to.
pub(crate) fn stations(
    table: &Table,
    progress: &Progress,
    run: &RunOf,
    running: bool,
    sample_for_tag: impl Fn(&str) -> Option<String>,
) -> PipelineMap {
    let map: &MetroMap = table.map;
    let samples = run.samples;
    let groups = merged_groups(samples);
    let failed = failed_steps(table, progress, run, &groups);
    let (mut at, unplaced) = group(
        table,
        progress,
        &failed,
        run,
        running,
        &sample_for_tag,
        &groups,
    );
    let mut out = Vec::new();
    let mut multiqc = None;
    for (id, part) in route(table, samples) {
        let units = at.remove(id).unwrap_or_default();
        if part == Route::Off && units.is_empty() {
            continue;
        }
        let study = table.study.contains(&id);
        // The units it serves, and any other one a step here ran for.
        let total = total(table, id, run, &groups, &units);
        let pictured = own_of(table, id);
        let mut station = fold(id, part, total, &units, running, pictured, study);
        if let Some((report, of)) = table.report {
            if id == of {
                multiqc = Some(station.state);
            }
            if id == report {
                // The report is MultiQC's: the mark is done when MultiQC is.
                station.total = 1;
                if let Some(state) = multiqc {
                    station.state = report_state(state);
                    station.done = u32::from(station.state != State::Waiting);
                    station.reused = u32::from(station.state == State::Reused);
                }
            }
        }
        out.push(station);
    }
    let lines = taken(table, samples, &groups);
    PipelineMap {
        pipeline: map.pipeline.clone(),
        release: map.release.clone(),
        commit: map.commit.clone(),
        line: lines.first().map(|l| l.id).unwrap_or_default().into(),
        more_lines: lines.iter().skip(1).map(|l| l.id.to_owned()).collect(),
        stations: out,
        unplaced: unplaced
            .into_iter()
            .map(|(name, state)| PipelineUnplaced { name, state })
            .collect(),
    }
}

/// The run's tasks by station and unit, each with whether it is the
/// station's own pictured step (one of its patterns), not a helper beside
/// it; and the steps with no place.
fn group<'a>(
    table: &'a Table,
    progress: &'a Progress,
    failed: &'a [Failed<'a>],
    run: &RunOf,
    running: bool,
    sample_for_tag: &impl Fn(&str) -> Option<String>,
    groups: &[(String, String)],
) -> (
    BTreeMap<&'a str, ByUnit<'a>>,
    BTreeMap<String, PipelineStepState>,
) {
    let map: &'a MetroMap = table.map;
    let own_step = |id: &str, task: &Task| {
        map.stations.iter().find(|s| s.id == id).is_some_and(|s| {
            s.steps
                .iter()
                .any(|e| matches(&map.scope, &task.process, e))
        })
    };
    let mut at: BTreeMap<&str, ByUnit> = BTreeMap::new();
    let mut unplaced: BTreeMap<String, PipelineStepState> = BTreeMap::new();
    for task in progress.tasks.values() {
        match place(table, &task.process) {
            Some(Place::Station(id)) => {
                let unit = unit_of(table, id, task, sample_for_tag, groups);
                let own = own_step(id, task);
                at.entry(id)
                    .or_default()
                    .entry(unit)
                    .or_default()
                    .push((task, own));
            }
            Some(Place::Reference) => {}
            None => {
                let name = task
                    .process
                    .rsplit(':')
                    .next()
                    .unwrap_or(&task.process)
                    .to_owned();
                let state = step_state(&[task], running);
                let entry = unplaced.entry(name).or_insert(state);
                *entry = worse(*entry, state);
            }
        }
    }
    // After Continue or Try Again: a unit Nextflow hasn't reported anything
    // for in this attempt keeps its earlier finished steps, so the map keeps
    // its last known states until Nextflow says which it reuses.
    let mut earlier: BTreeMap<&str, ByUnit> = BTreeMap::new();
    for task in progress
        .before
        .iter()
        .filter(|(hash, _)| !progress.tasks.contains_key(*hash))
        .map(|(_, task)| task)
    {
        if let Some(Place::Station(id)) = place(table, &task.process) {
            let unit = unit_of(table, id, task, sample_for_tag, groups);
            earlier
                .entry(id)
                .or_default()
                .entry(unit)
                .or_default()
                .push((task, own_step(id, task)));
        }
    }
    for (id, units) in earlier {
        // Only the units the station still serves, and the study's own: a
        // group's track kept from before isn't one after Continue without
        // the groups' tracks.
        let serves = expected(table, id, run, groups);
        let here = at.entry(id).or_default();
        for (unit, seen) in units {
            if unit.is_empty() || serves.contains(&unit) {
                here.entry(unit).or_insert(seen);
            }
        }
    }
    // A failure naming a step that never started fails its station's units.
    for f in failed {
        at.entry(f.station)
            .or_default()
            .entry(f.unit.clone())
            .or_default()
            .push((&f.task, true));
    }
    (at, unplaced)
}

/// A step that failed before any of its tasks started (its tool's image
/// couldn't be fetched), on the station it belongs to: for the failure's
/// sample, or for every unit the station serves when it names none. The
/// map, its popups and the study rows read it alike, through `group`.
pub(crate) struct Failed<'a> {
    station: &'a str,
    unit: String,
    task: Task,
}

/// This attempt's failures that name a step no task of it ran: each
/// becomes a failed step at that step's station.
fn failed_steps<'a>(
    table: &'a Table,
    progress: &Progress,
    run: &RunOf,
    groups: &[(String, String)],
) -> Vec<Failed<'a>> {
    let mut out = Vec::new();
    for failure in &progress.failures {
        let Some(step) = failure.step.as_deref() else {
            continue;
        };
        let ran = progress
            .tasks
            .values()
            .any(|t| t.process.rsplit(':').next() == Some(step));
        if ran {
            continue;
        }
        let Some(id) = station_of_step(table, step, run.samples) else {
            continue;
        };
        let units = match failure.sample.as_deref() {
            Some(sample) if !table.study.contains(&id) => vec![sample.to_owned()],
            _ => expected(table, id, run, groups),
        };
        for unit in units {
            out.push(Failed {
                station: id,
                unit,
                task: Task {
                    process: format!("{}:{step}", table.map.scope),
                    tag: None,
                    state: TaskState::Failed,
                    exit: None,
                    attempt: 1,
                    workdir: None,
                    retried: false,
                    submitted_at: 0,
                    ended_at: None,
                    realtime_ms: None,
                },
            });
        }
    }
    out
}

/// The station a step belongs to by its name alone (a failure names only
/// the step, `MACS3_CALLPEAK`): a station's own step, the one this run
/// stops at first; else a helper's.
fn station_of_step<'a>(table: &'a Table, step: &str, samples: &[SheetSample]) -> Option<&'a str> {
    let map: &'a MetroMap = table.map;
    let named = |ending: &str| ending.rsplit(':').next() == Some(step);
    let route = route(table, samples);
    let stops = |id: &str| route.iter().any(|(r, p)| *r == id && *p == Route::Stop);
    let own: Vec<&'a str> = map
        .stations
        .iter()
        .filter(|s| s.steps.iter().any(|e| named(e)))
        .map(|s| s.id.as_str())
        .collect();
    if let Some(id) = own.iter().find(|id| stops(id)).or(own.first()) {
        return Some(id);
    }
    let id = table
        .helpers
        .iter()
        .chain(table.exact)
        .find(|(ending, _)| named(ending))
        .map(|(_, id)| *id)?;
    map.stations
        .iter()
        .find(|s| s.id == id)
        .map(|s| s.id.as_str())
}

/// What a station's rows are read with: the sample a task's tag belongs
/// to, a task's log while it is there, and the time now (Unix seconds).
pub(crate) struct RowsWith<T, L> {
    pub sample_for_tag: T,
    pub log_of: L,
    pub now: u64,
}

/// One station's samples for its popup (`docs/design/metro-map-plan.md`,
/// phase 2): each sample's (or group's) state there, how long its steps
/// there took or have run (`now`, Unix seconds), and the log of its step
/// there (`log_of`, the file Show the Step's Log opens) while the work
/// folder holds it. At a station of samples, a step of the whole study
/// (a plot of every sample's peaks) has a row of its own after theirs.
pub(crate) fn station_rows(
    table: &Table,
    progress: &Progress,
    run: &RunOf,
    running: bool,
    id: &str,
    with: RowsWith<impl Fn(&str) -> Option<String>, impl Fn(&Task) -> Option<String>>,
) -> PipelineStationDetail {
    let RowsWith {
        sample_for_tag,
        log_of,
        now,
    } = with;
    let groups = merged_groups(run.samples);
    let failed = failed_steps(table, progress, run, &groups);
    let (mut at, _) = group(
        table,
        progress,
        &failed,
        run,
        running,
        &sample_for_tag,
        &groups,
    );
    if let Some((report, of)) = table.report.filter(|(report, _)| *report == id) {
        // The report is MultiQC's: done when MultiQC is, with its log.
        let units = at.remove(of).unwrap_or_default();
        let pictured = own_of(table, of);
        let total = total(table, of, run, &groups, &units);
        let multiqc = fold(of, Route::Stop, total, &units, running, pictured, true);
        let seen = units.get("").map(Vec::as_slice).unwrap_or_default();
        let mut row = row(String::new(), seen, pictured, running, now, &log_of);
        row.state = match report_state(multiqc.state) {
            State::Done => Row::Done,
            State::Reused => Row::Reused,
            _ => Row::Waiting,
        };
        if row.state == Row::Waiting {
            (row.seconds, row.log) = (None, None);
        }
        return PipelineStationDetail {
            id: report.to_owned(),
            rows: vec![row],
            logs_gone: progress.work_deleted,
        };
    }
    let mut units = at.remove(id).unwrap_or_default();
    let pictured = own_of(table, id);
    let study = table.study.contains(&id);
    let names = expected(table, id, run, &groups);
    let mut rows: Vec<PipelineStationRow> = names
        .into_iter()
        .map(|name| {
            let seen = units.remove(&name).unwrap_or_default();
            row(name, &seen, pictured, running, now, &log_of)
        })
        .collect();
    // A step that ran for a sample the sheet didn't foresee; then, at a
    // station of samples, the study's own step.
    let of_study = (!study).then(|| units.remove("")).flatten();
    for (name, seen) in units {
        rows.push(row(name, &seen, pictured, running, now, &log_of));
    }
    if let Some(seen) = of_study {
        let own = own_for(table, id, "");
        rows.push(row(String::new(), &seen, own, running, now, &log_of));
    }
    PipelineStationDetail {
        id: id.to_owned(),
        rows,
        logs_gone: progress.work_deleted,
    }
}

/// The units a station serves, in the sheet's order: none where nf-core
/// won't run it for this sheet (`table.when`); the study's one ("") at a
/// study station, and the groups' together where their line stops; the
/// samples with more than one lane at the station that joins lanes; the
/// merged groups where only the groups' line stops, the samples and then
/// the groups where both do; the samples where their line stops and the
/// controls where theirs does; every sample elsewhere.
fn expected(table: &Table, id: &str, run: &RunOf, groups: &[(String, String)]) -> Vec<String> {
    let samples = run.samples;
    if !held(table, id, samples) {
        return Vec::new();
    }
    let lines = taken(table, samples, groups);
    let stop = |kind: LineKind| {
        lines.iter().filter(|l| l.kind == kind).any(|l| {
            l.route.iter().any(|(r, stop)| *stop && *r == id)
                && !(kind == LineKind::Groups && run.groups_pass.contains(&id))
        })
    };
    let (for_samples, for_controls, for_groups) = (
        stop(LineKind::Samples),
        stop(LineKind::Controls),
        stop(LineKind::Groups),
    );
    let any = for_samples || for_controls || for_groups;
    if table.study.contains(&id) {
        // The study's, and the groups' together where their line stops.
        let mut out = vec![String::new()];
        if for_groups {
            out.push(THE_GROUPS.to_owned());
        }
        return out;
    }
    let mut out: Vec<String> = samples
        .iter()
        .filter(|s| table.joins_lanes != Some(id) || s.lanes.len() > 1)
        .filter(|s| {
            if is_control(s) {
                for_controls || !any
            } else {
                for_samples || !any
            }
        })
        .map(|s| s.name.clone())
        .collect();
    if for_groups {
        out.extend(groups.iter().map(|(_, name)| name.clone()));
    }
    out
}

/// How many units a station counts: the ones it serves, and any other one
/// a step there ran for; not the study's own step at a station of samples.
fn total(table: &Table, id: &str, run: &RunOf, groups: &[(String, String)], units: &ByUnit) -> u32 {
    let names = expected(table, id, run, groups);
    let study = table.study.contains(&id);
    (names.len()
        + units
            .keys()
            .filter(|k| !names.contains(k) && (study || !k.is_empty()))
            .count()) as u32
}

/// A study row's state from the map's own units (`table.rows`), by the rule
/// the map and the popup use: failed if one of its units failed, running if
/// one runs, done only when every one is done or reused, else waiting. None
/// where the table has no rule for the row, or the row covers no unit.
pub(crate) fn study_row(
    table: &Table,
    progress: &Progress,
    run: &RunOf,
    running: bool,
    step: PipelineStudyStep,
    sample_for_tag: impl Fn(&str) -> Option<String>,
) -> Option<PipelineStepState> {
    let (_, parts) = table.rows.iter().find(|(s, _)| *s == step)?;
    fold_row(&row_units(
        table,
        progress,
        run,
        running,
        parts,
        &sample_for_tag,
    ))
}

/// Whether a study row has a part in this run: it has no rule on the map,
/// or one of the stations it covers serves a unit here. "Comparing the
/// samples" has none when nf-core won't run DESeq2's check for this sheet:
/// the page leaves it out rather than say it waits.
pub(crate) fn row_in_run(table: &Table, run: &RunOf, step: PipelineStudyStep) -> bool {
    let Some((_, parts)) = table.rows.iter().find(|(s, _)| *s == step) else {
        return true;
    };
    let groups = merged_groups(run.samples);
    let route = route(table, run.samples);
    parts.iter().any(|(id, part)| {
        let stops = route.iter().any(|(r, p)| r == id && *p == Route::Stop);
        stops
            && match part {
                Part::All => !expected(table, id, run, &groups).is_empty(),
                Part::Groups => expected(table, id, run, &groups)
                    .iter()
                    .any(|n| groups.iter().any(|(_, name)| name == n)),
                Part::Study => false,
            }
    })
}

/// The states of the units a study row covers, station by station.
fn row_units(
    table: &Table,
    progress: &Progress,
    run: &RunOf,
    running: bool,
    parts: &[(&str, Part)],
    sample_for_tag: &impl Fn(&str) -> Option<String>,
) -> Vec<Row> {
    let groups = merged_groups(run.samples);
    let failed = failed_steps(table, progress, run, &groups);
    let (at, _) = group(
        table,
        progress,
        &failed,
        run,
        running,
        sample_for_tag,
        &groups,
    );
    // Only the stations this run stops at: Merge replicates isn't one when
    // no group has more than one sample.
    let stops: Vec<&str> = route(table, run.samples)
        .into_iter()
        .filter(|(_, part)| *part == Route::Stop)
        .map(|(id, _)| id)
        .collect();
    let mut states = Vec::new();
    for (id, part) in parts.iter().filter(|(id, _)| stops.contains(id)) {
        let units = at.get(id);
        let study = table.study.contains(id);
        let names: Vec<String> = match part {
            // Every unit the map counts there: the ones it serves, any other
            // a step there ran for, and at a station of samples the study's
            // own step while it works or fails, as the map's fold has it.
            Part::All => {
                let mut names = expected(table, id, run, &groups);
                for (name, seen) in units.into_iter().flatten() {
                    let counted = if name.is_empty() && !study {
                        matches!(
                            unit_state(seen, own_for(table, id, name), running),
                            Row::Failed | Row::Running | Row::TryingAgain
                        )
                    } else {
                        true
                    };
                    if counted && !names.contains(name) {
                        names.push(name.clone());
                    }
                }
                names
            }
            Part::Groups => expected(table, id, run, &groups)
                .into_iter()
                .filter(|n| groups.iter().any(|(_, name)| name == n))
                .collect(),
            Part::Study => units
                .filter(|u| u.contains_key(""))
                .map(|_| vec![String::new()])
                .unwrap_or_default(),
        };
        for name in names {
            let seen = units
                .and_then(|u| u.get(&name))
                .map(Vec::as_slice)
                .unwrap_or_default();
            states.push(unit_state(seen, own_for(table, id, &name), running));
        }
    }
    states
}

/// A row's state from its units' (none: no rule).
fn fold_row(states: &[Row]) -> Option<PipelineStepState> {
    if states.is_empty() {
        return None;
    }
    Some(if states.contains(&Row::Failed) {
        PipelineStepState::Failed
    } else if states
        .iter()
        .any(|s| matches!(s, Row::Running | Row::TryingAgain))
    {
        PipelineStepState::Running
    } else if states.iter().all(|s| matches!(s, Row::Done | Row::Reused)) {
        PipelineStepState::Done
    } else {
        PipelineStepState::Waiting
    })
}

/// The report's mark, from MultiQC's: done (or reused) when MultiQC is,
/// waiting until then.
fn report_state(multiqc: State) -> State {
    match multiqc {
        State::Done | State::Reused => multiqc,
        _ => State::Waiting,
    }
}

/// A failed attempt nf-core tries again, with no later attempt yet.
fn trying_again(task: &Task, tasks: &[&Task]) -> bool {
    task.state == TaskState::Failed
        && task.retried
        && !tasks
            .iter()
            .any(|o| o.process == task.process && o.attempt > task.attempt)
}

/// One sample's (or the study's) state at a station, from its tasks there,
/// each with whether it is the station's own pictured step. The map's
/// counts and the popup's rows both come from it. A sample is done here
/// when every task has finished (or failed and was tried again) and, if
/// the station has steps of its own, one of those finished.
fn unit_state(seen: &[(&Task, bool)], pictured: Own, running: bool) -> Row {
    let tasks: Vec<&Task> = seen.iter().map(|(t, _)| *t).collect();
    if tasks.is_empty() {
        return Row::Waiting;
    }
    if tasks.iter().any(|t| failed_for_good(t)) {
        return Row::Failed;
    }
    let busy = tasks
        .iter()
        .any(|t| t.state == TaskState::Running || trying_again(t, &tasks));
    if running && busy {
        return if tasks.iter().any(|t| t.retried) {
            Row::TryingAgain
        } else {
            Row::Running
        };
    }
    let own_done = (!pictured.pictured || seen.iter().any(|(t, own)| *own && finished(t)))
        && pictured.needs.iter().all(|ending| {
            seen.iter()
                .any(|(t, _)| finished(t) && t.process.ends_with(&format!(":{ending}")))
        });
    if own_done
        && tasks
            .iter()
            .all(|t| finished(t) || (t.retried && t.state == TaskState::Failed))
        && tasks.iter().any(|t| finished(t))
    {
        return if tasks
            .iter()
            .filter(|t| finished(t))
            .all(|t| t.state == TaskState::Cached)
        {
            Row::Reused
        } else {
            Row::Done
        };
    }
    if tasks
        .iter()
        .any(|t| t.state == TaskState::Aborted || (!running && t.state == TaskState::Running))
    {
        Row::Stopped
    } else {
        Row::Waiting
    }
}

/// One sample's row at a station.
fn row(
    sample: String,
    seen: &[(&Task, bool)],
    pictured: Own,
    running: bool,
    now: u64,
    log_of: &impl Fn(&Task) -> Option<String>,
) -> PipelineStationRow {
    let tasks: Vec<&Task> = seen.iter().map(|(t, _)| *t).collect();
    let state = unit_state(seen, pictured, running);
    let busy: Vec<&&Task> = tasks
        .iter()
        .filter(|t| t.state == TaskState::Running || trying_again(t, &tasks))
        .collect();
    let seconds = match state {
        Row::Waiting => None,
        Row::Running | Row::TryingAgain => busy
            .iter()
            .map(|t| t.submitted_at)
            .min()
            .map(|at| now.saturating_sub(at)),
        _ => {
            let ms: u64 = tasks.iter().filter_map(|t| t.realtime_ms).sum();
            (ms > 0).then_some(ms / 1000)
        }
    };
    // The log of the station's own step, its latest attempt; else a
    // helper's. A waiting sample has none.
    let log = seen
        .iter()
        .filter(|_| state != Row::Waiting)
        .filter(|(t, _)| t.workdir.is_some())
        .max_by_key(|(t, own)| (*own, t.attempt, t.submitted_at))
        .and_then(|(t, _)| log_of(t));
    PipelineStationRow {
        sample,
        state,
        seconds,
        log,
    }
}

/// One station's state from its tasks by sample. A sample is done here
/// once every task seen is finished and, where the station has steps of
/// its own (`pictured`), one of them is: a helper that runs before the
/// pictured step (the small sample taken to tell the strandedness) does
/// not make the station done.
fn fold(
    id: &str,
    part: Route,
    total: u32,
    units: &ByUnit,
    running: bool,
    pictured: Own,
    study: bool,
) -> PipelineStation {
    let mut station = PipelineStation {
        id: id.to_owned(),
        route: part,
        state: State::Waiting,
        done: 0,
        total,
        running: 0,
        reused: 0,
        failed: Vec::new(),
        retrying: false,
    };
    for (name, seen) in units {
        // At a station of samples the study's own step (a plot of every
        // sample's peaks) isn't one of its units: it shows only when it
        // works or fails.
        let of_study = name.is_empty() && !study;
        match unit_state(seen, pictured, running) {
            Row::Done | Row::Reused | Row::Waiting | Row::Stopped if of_study => {}
            Row::Failed => station.failed.push(if name.is_empty() {
                "the study".to_owned()
            } else {
                name.clone()
            }),
            Row::Running => station.running += 1,
            Row::TryingAgain => {
                station.running += 1;
                station.retrying = true;
            }
            Row::Done => station.done += 1,
            Row::Reused => {
                station.done += 1;
                station.reused += 1;
            }
            Row::Waiting | Row::Stopped => {}
        }
    }
    station.state = if !station.failed.is_empty() {
        State::Failed
    } else if station.running > 0 {
        State::Running
    } else if station.total > 0 && station.done >= station.total {
        if station.reused >= station.done {
            State::Reused
        } else {
            State::Done
        }
    } else if station.done > 0 {
        State::PartDone
    } else if part == Route::Stop {
        State::Waiting
    } else {
        State::NotInRun
    };
    station
}

/// A step with no place: its state, as the rows say it.
fn step_state(tasks: &[&Task], running: bool) -> PipelineStepState {
    if tasks.iter().any(|t| failed_for_good(t)) {
        PipelineStepState::Failed
    } else if running && tasks.iter().any(|t| t.state == TaskState::Running) {
        PipelineStepState::Running
    } else if tasks.iter().all(|t| finished(t)) {
        PipelineStepState::Done
    } else {
        PipelineStepState::Waiting
    }
}

fn worse(a: PipelineStepState, b: PipelineStepState) -> PipelineStepState {
    let rank = |s: PipelineStepState| match s {
        PipelineStepState::Failed => 3,
        PipelineStepState::Running => 2,
        PipelineStepState::Waiting => 1,
        PipelineStepState::Done => 0,
    };
    if rank(b) > rank(a) { b } else { a }
}

#[cfg(test)]
#[path = "map_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "map_atac_tests.rs"]
mod atac_tests;

#[cfg(test)]
#[path = "map_chip_tests.rs"]
mod chip_tests;
