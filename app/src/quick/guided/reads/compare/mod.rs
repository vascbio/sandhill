//! Both counts, side by side (FASTQ phase 4b; `docs/design/fastq-nfcore-plan.md`,
//! section 8; drawn in `docs/design/ui/fastq-nfcore/screens-page.html`,
//! screen 7): the comparison at the end of Read quality, with Use These
//! Counts and the changed genes both ways, from the background program's
//! `ReadsComparison` (`docs/protocol.md`, Both counts).
//!
//! - this file: every line, made from the background program's numbers;
//! - `view`: the section, drawn from plain values so each state is tested
//!   without a window;
//! - `run`: the workbench's side: reading the comparison, starting the
//!   changed genes, Use These Counts and the report's tick.

pub mod run;
pub mod view;

#[cfg(test)]
mod tests;

use sandhill_proto::{
    ReadsCompareChanged, ReadsCompareComparison, ReadsCompareGene, ReadsCompareGenes,
    ReadsComparison, ReadsDifferReason, ReadsIndex,
};

use super::pipeline::Way;
use crate::quick::guided::count;
use crate::units::duration;

pub const HEADING: &str = "Both counts, side by side";
pub const IN_USE: &str = "In use: Your samples and the steps after it read this table.";
pub const USE: &str = "Use These Counts";
pub const PER_SAMPLE: &str = "Per sample";
pub const PER_GENE: &str = "Per gene";
pub const DIFFER: &str = "The genes that differ most, as mean counts:";
pub const CHANGED: &str = "The changed genes";
pub const EXPECTED: &str = "What is expected to differ";
pub const NO_WINNER: &str = "Neither count is the true one: there is nothing to measure them against, so how closely they agree is the finding.";
pub const REPORT_TICK: &str = "Add a paragraph on the comparison to the report";
/// The changed genes wait for Find changed genes' groups and settings.
pub const WAITING_FOR_SETTINGS: &str = "Find changed genes runs on both tables once it has run on this analysis: the comparison uses its groups and settings.";
/// How many of the genes that differ most the table shows.
pub const DIFFER_SHOWN: usize = 4;

/// A way's name on its card.
pub fn way_name(way: Way) -> &'static str {
    match way {
        Way::Quick => "Quick count",
        Way::Pipeline => "Full pipeline",
    }
}

/// The table a way hands over, as the lines say it.
fn table_of(way: Way) -> &'static str {
    match way {
        Way::Quick => "the quick count’s table",
        Way::Pipeline => "the full pipeline’s table",
    }
}

/// The line under the cards after Use These Counts in this window.
pub fn after_line(way: Way) -> String {
    format!(
        "Your samples and the steps after it now read {}. They run again when you continue.",
        table_of(way)
    )
}

/// A card's lines: its tools, and how long counting took.
pub fn card_lines(c: &ReadsComparison, way: Way) -> Vec<String> {
    let (tools, seconds) = match way {
        Way::Quick => (
            match &c.quick_salmon {
                Some(salmon) => format!("fastp and Salmon {salmon}"),
                None => "fastp and Salmon".into(),
            },
            c.quick.elapsed_seconds,
        ),
        Way::Pipeline => (c.pipeline_release.clone(), c.pipeline.elapsed_seconds),
    };
    let mut lines = vec![tools];
    if let Some(seconds) = seconds.filter(|s| *s > 0) {
        lines.push(format!(
            "Counted in {}",
            duration(
                i64::try_from(seconds)
                    .unwrap_or(i64::MAX)
                    .saturating_mul(1000)
            )
        ));
    }
    lines
}

/// The way whose table is in use, as the comparison says it.
pub fn in_use(c: &ReadsComparison) -> Option<Way> {
    if c.pipeline.in_use {
        Some(Way::Pipeline)
    } else if c.quick.in_use {
        Some(Way::Quick)
    } else {
        None
    }
}

/// How many genes each table has and both share, and where the quick
/// count's extra genes are.
pub fn per_gene(g: &ReadsCompareGenes) -> String {
    let mut text = format!(
        "{} genes in the quick count’s table and {} in the full pipeline’s; {} in both.",
        count(g.quick as u64),
        count(g.pipeline as u64),
        count(g.both as u64)
    );
    let n = g.only_quick;
    if n > 0 {
        let extra = match g.only_quick_off_genome {
            Some(off) if off == n => format!(
                " The {} only in the quick count {} on the genome’s patches and alternative versions.",
                count(n as u64),
                if n == 1 { "is" } else { "are" }
            ),
            Some(off) if off > 0 => format!(
                " Of the {} only in the quick count, {} {} on the genome’s patches and alternative versions.",
                count(n as u64),
                count(off as u64),
                if off == 1 { "is" } else { "are" }
            ),
            _ => format!(
                " {} {} only in the quick count’s.",
                count(n as u64),
                if n == 1 { "is" } else { "are" }
            ),
        };
        text.push_str(&extra);
    }
    if g.only_pipeline > 0 {
        text.push_str(&format!(
            " {} {} only in the full pipeline’s.",
            count(g.only_pipeline as u64),
            if g.only_pipeline == 1 { "is" } else { "are" }
        ));
    }
    text
}

fn two(r: f64) -> String {
    format!("{r:.2}")
}

/// How closely each sample's two counts agree: "Each sample’s two counts
/// agree closely: the correlation of their logs is 0.99 in every sample."
pub fn agreement(c: &ReadsComparison) -> Option<String> {
    let (low, high) = (c.genes.correlation_low?, c.genes.correlation_high?);
    let range = if two(low) == two(high) {
        format!("{} in every sample", two(low))
    } else {
        format!("{} to {}", two(low), two(high))
    };
    if low >= 0.95 {
        return Some(format!(
            "Each sample’s two counts agree closely: the correlation of their logs is {range}."
        ));
    }
    let lowest = c
        .samples
        .iter()
        .filter_map(|s| s.correlation.map(|r| (r, s.sample.as_str())))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, sample)| sample);
    Some(match lowest {
        Some(sample) => format!(
            "Each sample’s two counts: the correlation of their logs is {range}, lowest in {sample}."
        ),
        None => format!("Each sample’s two counts: the correlation of their logs is {range}."),
    })
}

/// A count as the differ table shows it: "12,960".
pub fn mean(n: f64) -> String {
    count(n.round().max(0.0) as u64)
}

/// The differ table's rows: gene, both means, and why, the reason said in
/// full once and then "The same, on chromosome 19."
pub fn differ_rows(genes: &[ReadsCompareGene]) -> Vec<[String; 4]> {
    let mut said = false;
    genes
        .iter()
        .take(DIFFER_SHOWN)
        .map(|g| {
            let why = match &g.reason {
                Some(ReadsDifferReason::Copies { chromosome }) if said => {
                    format!("The same, on chromosome {chromosome}.")
                }
                Some(ReadsDifferReason::Copies { chromosome }) => {
                    said = true;
                    format!(
                        "In the quick count it shares its reads with its copies on alternative versions of chromosome {chromosome}."
                    )
                }
                None => "Not known.".into(),
            };
            [
                g.gene_name.clone(),
                mean(g.quick_mean),
                mean(g.pipeline_mean),
                why,
            ]
        })
        .collect()
}

/// The genes Find changed genes found: "Find changed genes on both tables,
/// with the same groups and settings (KO against WT):".
pub fn changed_intro(c: &ReadsCompareComparison) -> String {
    match &c.label {
        Some(label) => format!(
            "Find changed genes on both tables, with the same groups and settings ({label}):"
        ),
        None => "Find changed genes on both tables, with the same groups and settings:".into(),
    }
}

/// The sentence under the tiles.
pub fn changed_sentence(c: &ReadsCompareComparison) -> String {
    let one_way = c.only_quick + c.only_pipeline;
    let mut text = if one_way == 0 {
        format!(
            "{} found both ways; none only one way.",
            count(c.both as u64)
        )
    } else {
        format!(
            "{} found both ways; {} only with the quick count, {} only with the full pipeline{}.",
            count(c.both as u64),
            count(c.only_quick as u64),
            count(c.only_pipeline as u64),
            if c.near_cutoff * 2 > one_way {
                ", most near the cut-off"
            } else {
                ""
            }
        )
    };
    if let Some(r) = c.fold_change_correlation {
        if r >= 0.95 {
            text.push_str(&format!(
                " The fold changes of the {} agree closely: a correlation of {}.",
                count(c.both as u64),
                two(r)
            ));
        } else {
            text.push_str(&format!(
                " The fold changes of the {} have a correlation of {}.",
                count(c.both as u64),
                two(r)
            ));
        }
    }
    text
}

/// The changed genes' running line: "Finding changed genes on both
/// tables, with the same groups and settings · 1m 40s so far".
pub fn changed_running(started_at: Option<u64>, now: u64) -> String {
    let mut line =
        "Finding changed genes on both tables, with the same groups and settings".to_owned();
    if let Some(at) = started_at {
        let seconds = now.saturating_sub(at);
        line.push_str(&format!(
            " · {} so far",
            duration(
                i64::try_from(seconds)
                    .unwrap_or(i64::MAX)
                    .saturating_mul(1000)
            )
        ));
    }
    line
}

/// "paired, stranded (reverse)", as the per-sample table says it.
pub fn library(code: &str) -> String {
    let words = super::words::library_words(code);
    words
        .replacen("paired-end", "paired", 1)
        .replacen("single-end", "single", 1)
}

/// The per-sample table's library type: one label when both agree.
pub fn library_both(quick: Option<&str>, pipeline: Option<&str>) -> String {
    match (quick.map(library), pipeline.map(library)) {
        (Some(q), Some(p)) if q == p => q,
        (Some(q), Some(p)) => format!("{q}; {p}"),
        (Some(one), None) | (None, Some(one)) => one,
        (None, None) => String::new(),
    }
}

/// What is expected to differ, said plainly so nobody takes it for a
/// mistake.
pub fn expected(c: &ReadsComparison) -> Vec<String> {
    let mut lines = vec![
        "Two trimmers: fastp in the quick count, Trim Galore in the full pipeline.".to_owned(),
    ];
    lines.push(match c.quick_index {
        Some(ReadsIndex::Small) => "Two ways of placing reads: Salmon alone, against the transcripts only, or STAR aligning to the genome and Salmon counting from the alignments.".into(),
        _ => "Two ways of placing reads: Salmon alone, with the genome as a decoy, or STAR aligning to the genome and Salmon counting from the alignments.".into(),
    });
    if let (Some(quick), Some(full)) = (&c.quick_salmon, &c.pipeline_salmon) {
        lines.push(if quick == full {
            format!("Salmon {quick} in both.")
        } else {
            format!("Salmon {quick} in the quick count, {full} in the full pipeline.")
        });
    }
    let copies: Vec<String> = c
        .differ
        .iter()
        .take(DIFFER_SHOWN)
        .filter(|g| g.reason.is_some())
        .map(|g| g.gene_name.clone())
        .collect();
    let mut patches = "Genes on the genome’s patches and alternative versions, which only the quick count keeps. Where such a gene also has a copy on the main chromosomes, the quick count shares the reads between them".to_owned();
    match copies.as_slice() {
        [] => patches.push('.'),
        names => {
            patches.push_str(", as for ");
            patches.push_str(&super::pipeline::words::listed(names));
            patches.push_str(" above.");
        }
    }
    lines.push(patches);
    let mut one_way: Vec<String> = c
        .only_pipeline_samples
        .iter()
        .map(|s| format!("{s}, left out of the quick count"))
        .collect();
    one_way.extend(
        c.only_quick_samples
            .iter()
            .map(|s| format!("{s}, left out of the full pipeline")),
    );
    lines.push(if one_way.is_empty() {
        "Samples left out one way only: none here.".into()
    } else {
        format!("Samples left out one way only: {}.", one_way.join("; "))
    });
    lines
}

/// Where the files are: "Saved in results/compare/: the tables and the
/// figure."
pub fn saved(c: &ReadsComparison) -> String {
    if c.figure.is_some() {
        "Saved in results/compare/: the tables and the figure.".into()
    } else {
        "Saved in results/compare/: the tables.".into()
    }
}

/// The changed genes' comparisons, for the tiles.
pub fn comparisons(changed: &ReadsCompareChanged) -> &[ReadsCompareComparison] {
    &changed.comparisons
}
