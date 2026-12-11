//! A metro map's stations under the pointer (`docs/design/metro-map-plan.md`,
//! section 3, "Clicking a station", phase 2; drawing `tab`, Q1095): the
//! settled hover box with a station's name and count, and a click's popup
//! at the station with its name, one plain line on what it does, and a row
//! for each sample: its state, time and Log, which opens that step's own
//! log in the Viewer. Escape or a press elsewhere closes it; on the page
//! and in the tab alike.
//!
//! The page is drawn again with each new state, so what is open (the
//! station, its rows) is kept in [`MapUi`] on the workbench, and the popup
//! is drawn where it lasts ([`popup`]), against the station's place
//! ([`MapUi::anchor`]): each station of each map has its own lasting
//! anchor, made with the workbench, which the map drawn again gives to the
//! same station.

use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_proto::{
    PipelineStationDetail, PipelineStationRow, PipelineStationRowState as Row,
    PipelineStationState as State,
};

use super::{Frame, MapRun};
use crate::icons::icon;
use crate::look::{self, Floats, palette};
use crate::quick::view::small_button;
use crate::welcome::widgets::Kind;

/// Each station's name and what it does, in plain words (its popup and
/// hover box): nf-core/rnaseq's map, then the quick count's.
const WORDS: &[(&str, &str, &str)] = &[
    (
        "fastq_in",
        "Your reads",
        "The FASTQ files the run starts from.",
    ),
    (
        "cat_fastq",
        "cat FASTQ",
        "Joins a sample's files from several lanes into one.",
    ),
    (
        "fastqc_raw",
        "FastQC",
        "Measures the reads' quality as they came from the sequencer.",
    ),
    (
        "umi_tools_extract",
        "UMI-tools Extract",
        "Moves each read's molecular barcode into its name.",
    ),
    (
        "fastp",
        "fastp",
        "Trims adapters and low-quality ends from the reads.",
    ),
    (
        "trimgalore",
        "Trim Galore!",
        "Trims adapters and low-quality ends from the reads.",
    ),
    (
        "fastqc_trimmed",
        "FastQC",
        "Measures the reads' quality again after trimming.",
    ),
    (
        "bbsplit",
        "BBSplit",
        "Sets aside reads from other genomes, such as a contaminant's.",
    ),
    ("sortmerna", "SortMeRNA", "Takes out ribosomal RNA reads."),
    (
        "ribodetector",
        "RiboDetector",
        "Takes out ribosomal RNA reads.",
    ),
    (
        "bowtie2_rrna",
        "Bowtie2",
        "Takes out ribosomal RNA reads by aligning them to rRNA.",
    ),
    (
        "fastqc_filtered",
        "FastQC",
        "Measures the reads' quality again after the rRNA is out.",
    ),
    (
        "infer_strandedness",
        "Infer strandedness",
        "Tells from a small share of each sample's reads which strand they come from.",
    ),
    ("star", "STAR", "Aligns each sample's reads to the genome."),
    (
        "hisat2_align",
        "HISAT2",
        "Aligns each sample's reads to the genome.",
    ),
    (
        "bowtie2_align",
        "Bowtie2",
        "Aligns each sample's reads to the transcripts.",
    ),
    (
        "rsem",
        "RSEM",
        "Aligns each sample's reads and counts them for each gene.",
    ),
    (
        "salmon_quant",
        "Salmon",
        "Counts each sample's reads for each transcript, from the alignments.",
    ),
    (
        "umi_tools_dedup",
        "UMI-tools Dedup",
        "Takes out duplicate reads that share a molecular barcode.",
    ),
    (
        "tximport_ga",
        "tximport",
        "Adds the transcripts' counts up into one table for each gene.",
    ),
    (
        "summarized_exp_ga",
        "Summarized experiment",
        "Saves the counts as one R object for the study.",
    ),
    (
        "multiqc_bowtie2",
        "MultiQC",
        "Gathers every quality measure into one report.",
    ),
    (
        "report_bowtie2",
        "The report",
        "MultiQC's report, a web page.",
    ),
    (
        "salmon_pseudo",
        "Salmon",
        "Counts each sample's reads for each transcript, without aligning them.",
    ),
    (
        "kallisto",
        "Kallisto",
        "Counts each sample's reads for each transcript, without aligning them.",
    ),
    (
        "tximport_pa",
        "tximport",
        "Adds the transcripts' counts up into one table for each gene.",
    ),
    (
        "summarized_exp_pa",
        "Summarized experiment",
        "Saves the counts as one R object for the study.",
    ),
    (
        "multiqc_quant",
        "MultiQC",
        "Gathers every quality measure into one report.",
    ),
    (
        "report_quant",
        "The report",
        "MultiQC's report, a web page.",
    ),
    ("picard", "Picard", "Marks reads that are copies of others."),
    (
        "bedtools",
        "BEDTools",
        "Measures the coverage along the genome, for the tracks.",
    ),
    (
        "bedgraph",
        "bedGraphToBigWig",
        "Writes the coverage as bigWig tracks for a genome browser.",
    ),
    (
        "stringtie",
        "StringTie",
        "Puts together the transcripts each sample's reads show.",
    ),
    (
        "rseqc",
        "RSeQC",
        "Checks the alignments: where reads fall in genes, their strand and pairs.",
    ),
    (
        "preseq",
        "Preseq",
        "Estimates how many new molecules deeper sequencing would find.",
    ),
    (
        "qualimap",
        "Qualimap",
        "Checks how evenly reads cover the genes, from one end to the other.",
    ),
    (
        "dupradar",
        "dupRadar",
        "Checks whether copied reads come from highly expressed genes.",
    ),
    (
        "featurecounts",
        "featureCounts",
        "Counts reads by kind of gene, such as rRNA or protein coding.",
    ),
    (
        "deseq2_pca",
        "DESeq2 PCA",
        "Draws how the samples group, from the counts.",
    ),
    (
        "kraken2",
        "Kraken2/Bracken",
        "Looks for reads from bacteria and other species.",
    ),
    (
        "sylph",
        "Sylph",
        "Looks for reads from bacteria and other species.",
    ),
    (
        "multiqc_final",
        "MultiQC",
        "Gathers every quality measure into one report.",
    ),
    (
        "report_final",
        "The report",
        "MultiQC's report, a web page.",
    ),
    // The quick count's small map (Q1096).
    (
        "salmon",
        "Salmon",
        "Counts each sample's reads for each transcript.",
    ),
    (
        "tximport",
        "tximport",
        "Adds the transcripts' counts up into one table for each gene.",
    ),
    (
        "multiqc",
        "MultiQC",
        "Gathers every quality measure into one report.",
    ),
    ("report", "The report", "MultiQC's report, a web page."),
];

/// The Bulk ATAC-seq map's stations (Sandhill's map of nf-core/atacseq,
/// phase 3), looked up first on that map: some share an id with nf-core
/// /rnaseq's and do a little more here (Picard merges each sample's files).
const ATAC_WORDS: &[(&str, &str, &str)] = &[
    (
        "fastq_in",
        "Your reads",
        "The FASTQ files the run starts from, once nf-core has checked the sample sheet.",
    ),
    (
        "fastqc",
        "FastQC",
        "Measures the reads' quality as they came from the sequencer.",
    ),
    ("bwa", "BWA", "Aligns each sample's reads to the genome."),
    (
        "bowtie2",
        "Bowtie2",
        "Aligns each sample's reads to the genome.",
    ),
    (
        "chromap",
        "Chromap",
        "Aligns each sample's reads to the genome.",
    ),
    (
        "picard",
        "Picard",
        "Joins each sample's files and marks reads that are copies of others.",
    ),
    (
        "filtering",
        "Filtering",
        "Leaves out copied reads, reads on mitochondrial DNA or in problem regions, and badly placed pairs.",
    ),
    (
        "merge_groups",
        "Merge replicates",
        "Joins each group's samples into one and marks copied reads again.",
    ),
    (
        "picard_metrics",
        "Picard metrics",
        "Measures each sample's alignments: insert sizes and how reads were placed.",
    ),
    (
        "preseq",
        "Preseq",
        "Estimates how many new fragments deeper sequencing would find.",
    ),
    (
        "bigwig",
        "bigWig tracks",
        "Writes each sample's and each group's coverage as a track for a genome browser.",
    ),
    (
        "deeptools",
        "deepTools",
        "Draws the coverage around genes and how evenly reads are spread.",
    ),
    (
        "macs3",
        "MACS3",
        "Finds the open regions (the peaks) of each sample and each group.",
    ),
    ("homer", "HOMER", "Says which genes the peaks lie near."),
    (
        "ataqv",
        "ataqv",
        "Checks each sample's ATAC-seq quality: fragment sizes and signal at gene starts.",
    ),
    (
        "consensus",
        "Shared regions",
        "Joins the peaks into the regions the samples share, and the groups'.",
    ),
    (
        "featurecounts",
        "featureCounts",
        "Counts each sample's reads in the shared regions.",
    ),
    (
        "deseq2",
        "DESeq2",
        "Checks how the samples group, from the counts in the shared regions.",
    ),
    (
        "igv",
        "IGV session",
        "Writes a session that opens the tracks and peaks in IGV.",
    ),
    (
        "multiqc",
        "MultiQC",
        "Gathers every quality measure into one report.",
    ),
    (
        "report_final",
        "The report",
        "MultiQC's report, a web page.",
    ),
];

/// The ChIP-seq map's stations (Sandhill's map of nf-core/chipseq, phase
/// 4), looked up first on that map: a station runs for the samples and
/// their controls where both lines stop.
const CHIP_WORDS: &[(&str, &str, &str)] = &[
    (
        "fastq_in",
        "Your reads",
        "The FASTQ files the run starts from, once nf-core has checked the sample sheet.",
    ),
    (
        "fastqc",
        "FastQC",
        "Measures the reads' quality as they came from the sequencer.",
    ),
    (
        "trimgalore",
        "Trim Galore!",
        "Trims adapters and poor bases from the reads' ends.",
    ),
    (
        "bwa",
        "BWA",
        "Aligns each sample's and each control's reads to the genome.",
    ),
    ("bowtie2", "Bowtie2", "Aligns the reads to the genome."),
    ("chromap", "Chromap", "Aligns the reads to the genome."),
    ("star", "STAR", "Aligns the reads to the genome."),
    (
        "picard",
        "Picard",
        "Joins each sample's files and marks reads that are copies of others.",
    ),
    (
        "filtering",
        "Filtering",
        "Leaves out copied reads, reads in problem regions and badly placed ones.",
    ),
    (
        "picard_metrics",
        "Picard metrics",
        "Measures each sample's and each control's alignments.",
    ),
    (
        "preseq",
        "Preseq",
        "Estimates how many new fragments deeper sequencing would find.",
    ),
    (
        "bigwig",
        "bigWig tracks",
        "Writes each sample's and each control's coverage as a track for a genome browser.",
    ),
    (
        "deeptools",
        "deepTools",
        "Draws each sample's fingerprint beside its control's: how strongly its reads gather.",
    ),
    (
        "crosscorrelation",
        "Cross-correlation",
        "Measures the strand cross-correlation (NSC and RSC) of each sample and each control.",
    ),
    (
        "macs3",
        "MACS3",
        "Finds each sample's peaks against its control.",
    ),
    ("homer", "HOMER", "Says which genes the peaks lie near."),
    (
        "consensus",
        "Shared regions",
        "Merges the samples' peaks into the antibody's regions.",
    ),
    (
        "featurecounts",
        "featureCounts",
        "Counts each sample's reads in the merged peaks.",
    ),
    (
        "deseq2",
        "DESeq2",
        "Checks how the samples group, from the counts in the merged peaks.",
    ),
    (
        "igv",
        "IGV session",
        "Writes a session that opens the tracks and peaks in IGV.",
    ),
    (
        "multiqc",
        "MultiQC",
        "Gathers every quality measure into one report.",
    ),
    (
        "report_final",
        "The report",
        "MultiQC's report, a web page.",
    ),
];

/// The CUT&RUN and CUT&Tag map's stations (Sandhill's map of
/// nf-core/cutandrun, phase 5), the same words for both methods: nf-core
/// runs them alike. The legend names the method, the peak finder and the
/// controls' kind.
const CUT_WORDS: &[(&str, &str, &str)] = &[
    (
        "fastq_in",
        "Your reads",
        "The FASTQ files the run starts from, once nf-core has checked the sample sheet.",
    ),
    (
        "cat_fastq",
        "cat FASTQ",
        "Joins a sample's files from several lanes into one.",
    ),
    (
        "fastqc",
        "FastQC",
        "Runs on its own only when the reads aren't trimmed; Trim Galore! runs it here.",
    ),
    (
        "trimgalore",
        "Trim Galore!",
        "Trims adapters and poor bases from the reads' ends, and measures the reads' quality with FastQC before and after.",
    ),
    (
        "bowtie2",
        "Bowtie2",
        "Aligns each sample's and each control's read pairs to the genome.",
    ),
    (
        "spikein",
        "Spike-in",
        "Aligns each library to the E. coli genome too, to scale its track by those reads.",
    ),
    (
        "filtering",
        "Filtering",
        "Leaves out badly placed reads and reads in problem regions.",
    ),
    (
        "preseq",
        "Preseq",
        "Estimates how many new fragments deeper sequencing would find. It can fail on a small library; nf-core carries on without it.",
    ),
    ("picard", "Picard", "Marks reads that are copies of others."),
    (
        "dedup",
        "Remove duplicates",
        "Removes the copies from each control. The samples keep theirs, as nf-core advises for these methods.",
    ),
    (
        "bigwig",
        "bigWig tracks",
        "Writes each sample's and each control's coverage as a track for a genome browser.",
    ),
    (
        "deeptools",
        "deepTools",
        "Draws each sample's and each control's fingerprint: how strongly its reads gather.",
    ),
    (
        "correlation",
        "Correlation",
        "Compares every sample and control across the genome: a correlation heat map and a PCA.",
    ),
    (
        "seacr",
        "SEACR",
        "Finds each sample's peaks against its control, or its strongest regions without one.",
    ),
    (
        "macs2",
        "MACS2",
        "Finds each sample's peaks against its input DNA.",
    ),
    (
        "peak_checks",
        "Peak checks",
        "Counts each sample's peaks and how its replicates' peaks overlap.",
    ),
    (
        "fraglen",
        "Fragment lengths",
        "Takes each sample's fragments from its alignment and measures their lengths, for the histogram of all of them.",
    ),
    (
        "consensus",
        "Merged peaks",
        "Merges every sample's peaks into the antibody's peaks.",
    ),
    (
        "heatmaps",
        "Heat maps",
        "deepTools' heat maps around genes and peaks: Sandhill turns them off.",
    ),
    (
        "igv",
        "IGV session",
        "Writes a session that opens the tracks and peaks in IGV.",
    ),
    (
        "multiqc",
        "MultiQC",
        "Gathers every quality measure into one report.",
    ),
    (
        "report_final",
        "The report",
        "MultiQC's report, a web page.",
    ),
];

/// A station's name and what it does on nf-core/rnaseq's map or the quick
/// count's.
pub(crate) fn words_of(id: &str) -> (&'static str, &'static str) {
    WORDS
        .iter()
        .find(|(i, ..)| *i == id)
        .map_or(("This step", ""), |(_, name, does)| (*name, *does))
}

/// A station's name and what it does on `data`'s map.
pub(crate) fn words_in(data: &super::MapData, id: &str) -> (&'static str, &'static str) {
    if std::ptr::eq(data, &*super::ATACSEQ)
        && let Some((_, name, does)) = ATAC_WORDS.iter().find(|(i, ..)| *i == id)
    {
        return (name, does);
    }
    if std::ptr::eq(data, &*super::CHIPSEQ)
        && let Some((_, name, does)) = CHIP_WORDS.iter().find(|(i, ..)| *i == id)
    {
        return (name, does);
    }
    if std::ptr::eq(data, &*super::CUTANDRUN)
        && let Some((_, name, does)) = CUT_WORDS.iter().find(|(i, ..)| *i == id)
    {
        return (name, does);
    }
    words_of(id)
}

/// Which map a popup belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Where {
    Page,
    Tab,
    /// The quick count's small map (Q1181).
    Quick,
}

/// Each station's place on each map, by map and station id.
type Anchors = std::collections::HashMap<(Where, String), ElementRef>;

/// What a map's reader has open, kept on the workbench so the page drawn
/// again with each new state keeps it.
#[derive(Clone, Copy)]
pub(crate) struct MapUi {
    /// The station whose popup is open, and on which map.
    pub popup: Signal<Option<(Where, String)>>,
    /// Its samples: none while they are asked for.
    pub detail: Signal<Option<Result<PipelineStationDetail, String>>>,
    /// Each station's place, the popup drawn against it: made here, with
    /// what owns the map (the workbench), so it lasts as the map is drawn
    /// again and is there before a popup opens.
    anchors: Signal<Rc<Anchors>>,
}

impl MapUi {
    pub(crate) fn new() -> Self {
        // Every station of every map: the maps share some ids.
        let anchors: Anchors = [Where::Page, Where::Tab]
            .into_iter()
            .flat_map(|place| {
                super::RNASEQ
                    .stations
                    .iter()
                    .chain(super::ATACSEQ.stations.iter())
                    .chain(super::CHIPSEQ.stations.iter())
                    .chain(super::CUTANDRUN.stations.iter())
                    .map(move |st| (place, st.id.clone()))
            })
            .chain(
                super::QUICK
                    .stations
                    .iter()
                    .map(|st| (Where::Quick, st.id.clone())),
            )
            .collect::<std::collections::HashSet<_>>()
            .into_iter()
            .map(|key| (key, element_ref()))
            .collect();
        MapUi {
            popup: signal(None),
            detail: signal(None),
            anchors: signal(Rc::new(anchors)),
        }
    }

    /// A station's place on `place`'s map.
    pub(crate) fn anchor(&self, place: Where, id: &str) -> Option<ElementRef> {
        self.anchors
            .with_untracked(|a| a.get(&(place, id.to_owned())).copied())
    }

    pub(crate) fn close(&self) {
        if self.popup.get_untracked().is_some() {
            batch(|| {
                self.popup.set(None);
                self.detail.set(None);
            });
        }
    }

    /// The station open on `place`'s map, if any.
    fn open_on(&self, place: Where) -> Option<String> {
        self.popup
            .get()
            .and_then(|(w, id)| (w == place).then_some(id))
    }
}

/// What a map's stations do when pressed.
#[derive(Clone)]
pub(crate) struct MapActs {
    pub ui: MapUi,
    /// Open the Map: the map's own tab. None in the tab itself.
    pub open: Option<Rc<dyn Fn()>>,
    /// Asks the background program for a station's samples; the answer
    /// goes to [`MapUi::detail`].
    pub ask: Rc<dyn Fn(String)>,
    /// Opens a step's log in the Viewer (Show the Step's Log).
    pub log: Rc<dyn Fn(String)>,
}

/// The settled hover box's words: "STAR · 5 of 8 done · 2 running".
pub(crate) fn hover_words(run: &MapRun, id: &str) -> String {
    let (name, _) = words_in(run.data, id);
    let Some(st) = run.stations.iter().find(|s| s.id == id) else {
        return format!("{name} · not in this run");
    };
    let mut parts: Vec<String> = vec![name.to_owned()];
    match st.state {
        State::NotInRun => parts.push("not in this run".into()),
        State::Waiting => parts.push("waiting".into()),
        State::Failed => parts.push(format!("failed for {}", st.failed.join(", "))),
        _ if st.total > 1 => {
            parts.push(format!("{} of {} done", st.done, st.total));
            if st.running > 0 {
                parts.push(format!("{} running", st.running));
            }
            if st.reused > 0 {
                parts.push(format!("{} reused", st.reused));
            }
        }
        State::Running => parts.push("running".into()),
        State::Reused => parts.push("kept from the run before".into()),
        State::Done | State::PartDone => parts.push("done".into()),
    }
    if st.retrying {
        parts.push("trying again with more memory".into());
    }
    parts.join(" · ")
}

/// The stations' places on the map in `frame`, each with its hover box
/// and, where `acts` are given, opening its popup when pressed.
pub(crate) fn hit_layer(run: &MapRun, frame: Frame, acts: Option<&MapActs>, place: Where) -> View {
    let run = run.clone();
    let acts = acts.cloned();
    view()
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .size_full()
        .child({
            let mut layer = view().absolute().top(px(0.0)).left(px(0.0)).size_full();
            for st in &run.data.stations {
                let (cx, cy) = run.data.at(frame, st.x, st.y);
                // At least a comfortable target, whatever the scale.
                let (w, h) = if st.file.is_some() {
                    (
                        ((22.0 * frame.s) as f32).max(14.0),
                        ((28.0 * frame.s) as f32).max(18.0),
                    )
                } else {
                    (
                        ((st.w * frame.s) as f32).max(14.0),
                        ((st.h * frame.s) as f32).max(18.0),
                    )
                };
                let words = hover_words(&run, &st.id);
                let mut v = view()
                    .absolute()
                    .left(px(cx - w / 2.0))
                    .top(px(cy - h / 2.0))
                    .w(px(w))
                    .h(px(h))
                    .test_id(&format!("station-{}", st.id))
                    .tooltip(look::tip(&words))
                    .accessible(true)
                    .label(words);
                if let Some(a) = &acts {
                    let (a, id) = (a.clone(), st.id.clone());
                    // A step these settings skip has nothing to ask.
                    let skipped = run
                        .stations
                        .iter()
                        .find(|s| s.id == st.id)
                        .is_none_or(|s| s.state == State::NotInRun);
                    v = v.on_press(move || {
                        batch(|| {
                            a.ui.detail.set(None);
                            a.ui.popup.set(Some((place, id.clone())));
                        });
                        if !skipped {
                            (a.ask)(id.clone());
                        }
                    });
                    if let Some(anchor) = a.ui.anchor(place, &st.id) {
                        v = v.element_ref(&anchor);
                    }
                }
                layer = layer.child(v);
            }
            layer
        })
}

/// The popup at the open station of `place`'s map, drawn where it lasts:
/// `run_of` gives the map's run as it is now.
pub(crate) fn popup(run_of: Rc<dyn Fn() -> Option<MapRun>>, acts: MapActs, place: Where) -> View {
    let ui = acts.ui;
    view().absolute().child(dynamic(move || {
        let id = ui.open_on(place)?;
        let anchor = ui.anchor(place, &id)?;
        let (run_of, log) = (run_of.clone(), acts.log.clone());
        Some(
            overlay()
                .anchor(&anchor)
                .placement(Placement::Bottom)
                .align(Align::Start)
                .offset(px(look::GAP_4))
                .on_press_outside(move |_: &Point<Points>| ui.close())
                .on_cancel(move |_: &()| ui.close())
                .child(dynamic(move || {
                    let run = run_of();
                    Some(card(run.as_ref(), &id, ui.detail.get(), &log))
                })),
        )
    }))
}

/// The popup's card: the station's name, what it does and its count, then
/// a row for each sample.
fn card(
    run: Option<&MapRun>,
    id: &str,
    detail: Option<Result<PipelineStationDetail, String>>,
    log: &Rc<dyn Fn(String)>,
) -> View {
    let p = palette();
    let (name, does) = run.map_or_else(|| words_of(id), |r| words_in(r.data, id));
    let station = run.and_then(|r| r.stations.iter().find(|s| s.id == id));
    let skipped = station.is_none_or(|s| s.state == State::NotInRun);
    let count = station
        .filter(|s| s.total > 1 && !skipped)
        .map(|s| {
            // A run with the groups' line counts groups beside samples.
            let what = if run.is_some_and(|r| r.lines.len() > 1) {
                ""
            } else {
                " samples"
            };
            let mut c = format!(" {} of {}{what} done", s.done, s.total);
            if s.running > 0 {
                c.push_str(&format!(", {} running", s.running));
            }
            c.push('.');
            c
        })
        .unwrap_or_default();
    let mut card = view()
        .on_float()
        .w(px(340.0))
        .py(px(look::GAP_8))
        .gap(px(look::GAP_6))
        .test_id("station-popup")
        .child(
            view()
                .px(px(look::GAP_12))
                .gap(px(look::GAP_2))
                .child(
                    text(name)
                        .font_weight(FontWeight::SEMIBOLD)
                        .number_of_lines(1),
                )
                .child(
                    text(format!("{does}{count}"))
                        .text_size(move || px(look::small()))
                        .text_color(p.muted),
                ),
        );
    let note = |words: &str| {
        view().px(px(look::GAP_12)).child(
            text(words.to_owned())
                .text_size(move || px(look::small()))
                .text_color(p.muted),
        )
    };
    if skipped {
        return card.child(note("Not in this run: its settings skip this step."));
    }
    card = card.child(view().h(px(look::HAIRLINE)).bg(p.line));
    match detail {
        None => card.child(note("Reading the samples…")),
        Some(Err(why)) => card.child(note(&why)),
        Some(Ok(detail)) => {
            let gone = detail.logs_gone;
            // Beside the groups' row the study's is the samples'.
            let with_groups = detail.rows.iter().any(|r| r.sample == THE_GROUPS);
            for (ix, row) in detail.rows.iter().enumerate() {
                card = card.child(sample_row(ix, row, log, with_groups));
            }
            if gone {
                card = card.child(note("The steps' logs went with the work folder."));
            }
            card
        }
    }
}

/// The words of a sample's state at a station.
pub(crate) fn row_words(state: Row) -> &'static str {
    match state {
        Row::Waiting => "Waiting",
        Row::Running => "Running",
        Row::TryingAgain => "Trying again with more memory",
        Row::Done => "Done",
        Row::Reused => "Reused",
        Row::Failed => "Failed",
        Row::Stopped => "Stopped",
    }
}

/// The daemon's name for a study station's row of the merged groups.
const THE_GROUPS: &str = "The groups";

fn sample_row(
    ix: usize,
    row: &PipelineStationRow,
    log: &Rc<dyn Fn(String)>,
    with_groups: bool,
) -> View {
    let p = palette();
    let small = move || px(look::small());
    let words = row_words(row.state);
    let mark: View = match row.state {
        Row::Done => view().child(icon("step.done", look::icon_small, p.ok)),
        Row::Reused => view()
            .opacity(0.55)
            .child(icon("step.done", look::icon_small, p.ok)),
        Row::Failed => view().child(icon("step.failed", look::icon_small, p.err)),
        Row::Running | Row::TryingAgain => look::motion::spinner(look::icon_small),
        Row::Waiting | Row::Stopped => view().w(move || px(look::icon_small())),
    };
    let quiet = matches!(row.state, Row::Waiting | Row::Stopped);
    let time = row
        .seconds
        .map(|s| crate::units::duration(i64::try_from(s).unwrap_or(i64::MAX).saturating_mul(1000)))
        .unwrap_or_default();
    let log_button = row.log.clone().map(|path| {
        let log = log.clone();
        small_button("Log", Kind::Plain, true, move || log(path.clone()))
            .test_id(&format!("station-log-{ix}"))
    });
    view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_6))
        .px(px(look::GAP_12))
        .min_h(move || px(look::row()))
        .test_id(&format!("station-row-{ix}"))
        .child(
            text(if row.sample.is_empty() && with_groups {
                "The samples".to_owned()
            } else if row.sample.is_empty() {
                "The study".to_owned()
            } else {
                row.sample.clone()
            })
            .text_size(small)
            .number_of_lines(1)
            // Cut in the middle: ChIP-seq's "GM12878_CTCF_rep1" and
            // "…_rep2" differ only at their ends.
            .text_overflow(nsh_core::EllipsizeMode::Middle)
            .w(px(96.0))
            .flex_none(),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_4))
                .flex_1()
                .min_w(px(0.0))
                .child(mark)
                .child(
                    text(words)
                        .text_size(small)
                        .text_color(if quiet { p.muted } else { p.text })
                        .number_of_lines(2),
                ),
        )
        .child(
            text(time)
                .text_size(small)
                .text_color(p.muted)
                .tabular_nums()
                .text_right()
                .w(px(58.0))
                .flex_none(),
        )
        .child(
            view()
                .w(px(44.0))
                .flex_none()
                .items_end()
                .children(log_button),
        )
}

#[cfg(test)]
#[path = "metro_stations_tests.rs"]
mod tests;
