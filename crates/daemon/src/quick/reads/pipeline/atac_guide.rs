//! The Bulk ATAC-seq Guide after the peaks: where its R steps find the
//! release's annotation and gene table and nf-core's genome copy
//! (Juanjose, 2026-12-06, `docs/design/atacseq-plan.md`, section 7).
//!
//! Nearby genes' gene table is made once per release from its annotation
//! and kept in the release folder beside BWA's index (question 788): a run
//! that makes it holds the folder's build lock, and a receipt says what it
//! was made from once it is kept.

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use sandhill_proto::{ATAC_GENE_TABLE_DIR, ATAC_GENE_TABLE_RECEIPT};
use serde::{Deserialize, Serialize};

use crate::quick::reads::reference::{atac as reference_files, pipeline as sources};
use crate::quick::{guided, record};

/// The gene table's two files, as the R step writes them.
pub(crate) const GENE_TABLE_FILES: [&str; 2] = ["genes.sqlite", "gene-names.tsv"];

/// What the Guide's R steps read outside the hand-over's own files.
#[derive(Debug, Clone)]
pub(crate) struct GuidePaths {
    /// The GTF nf-core was given: the release's annotation, kept to the
    /// assembly's sequences.
    pub gtf: PathBuf,
    /// The gene table's folder in the release folder.
    pub gene_table: PathBuf,
    /// The GENCODE annotation the GTF was made from, as the record names it.
    pub annotation: String,
    /// nf-core's genome copy, relative to the project, when the run kept it.
    pub genome: Option<String>,
    pub human: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct GeneTableReceipt {
    pub annotation: String,
    pub gtf_bytes: u64,
    pub built_on: String,
    pub built_by: String,
    pub bytes: u64,
}

/// The paths of the ATAC-seq analysis in `project`, from its record.
pub(crate) fn paths(project: &Path) -> Result<GuidePaths> {
    let analysis = guided::read(project)?;
    // ChIP-seq's Signal draws the same genes (its Genes row refused on
    // ENCODE's CTCF run, 2026-12-08).
    ensure!(
        analysis.kind.peaks(),
        "This step belongs to a Bulk ATAC-seq or ChIP-seq analysis."
    );
    let pipeline = analysis
        .reads
        .as_ref()
        .and_then(|reads| reads.pipeline.as_deref())
        .context("Find the peaks first.")?;
    let atac = pipeline
        .atac
        .as_ref()
        .context("This analysis has no ATAC-seq run on record. Find the peaks first.")?;
    let gtf_file = atac
        .reference_files
        .iter()
        .find(|file| file.label == reference_files::GTF)
        .context("The run's annotation isn't on record. Find the peaks again.")?;
    let gtf = PathBuf::from(&gtf_file.path);
    // The GTF is in the release's `atacseq` or `chipseq` folder; the gene
    // table goes beside BWA's index, in the release folder itself.
    let folder = gtf
        .parent()
        .context("The run's annotation has no folder.")?;
    let release = if folder
        .file_name()
        .is_some_and(|name| name == "atacseq" || name == "chipseq")
    {
        folder.parent().unwrap_or(folder)
    } else {
        folder
    };
    Ok(GuidePaths {
        human: pipeline.reference.organism == sandhill_proto::ReadsOrganism::Human,
        gene_table: release.join(ATAC_GENE_TABLE_DIR),
        annotation: gtf_file.source.clone(),
        gtf,
        // A CUT&RUN or CUT&Tag run handed over before its genome copy was
        // recorded: found beside the IGV session.
        genome: atac
            .outputs
            .genome
            .as_ref()
            .map(|genome| genome.path.clone())
            .or_else(|| {
                analysis
                    .chip()
                    .filter(|chip| chip.method.is_cut())
                    .and_then(|_| super::cutrun_outputs::genome_copy(project))
                    .map(|genome| genome.path)
            }),
    })
}

/// Whether the release already keeps a gene table made from `annotation`.
pub(crate) fn gene_table_kept(paths: &GuidePaths) -> bool {
    receipt(&paths.gene_table).is_some_and(|saved| {
        saved.annotation == paths.annotation
            && fs::metadata(&paths.gtf).map_or(0, |meta| meta.len()) == saved.gtf_bytes
    }) && GENE_TABLE_FILES
        .iter()
        .all(|name| paths.gene_table.join(name).is_file())
}

pub(crate) fn receipt(folder: &Path) -> Option<GeneTableReceipt> {
    serde_json::from_slice(&fs::read(folder.join(ATAC_GENE_TABLE_RECEIPT)).ok()?).ok()
}

/// The lock a run holds while it makes the release's gene table; a second
/// analysis waits for it.
pub(crate) fn gene_table_lock(folder: &Path) -> io::Result<File> {
    folder_lock(folder, true)
}

/// The same lock without waiting: an error while another holds it.
pub(crate) fn gene_table_lock_now(folder: &Path) -> io::Result<File> {
    folder_lock(folder, false)
}

fn folder_lock(folder: &Path, wait: bool) -> io::Result<File> {
    let name = folder
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| ATAC_GENE_TABLE_DIR.to_owned());
    sources::lock(
        &folder.with_file_name(format!(".{name}-build.lock")),
        wait,
        false,
    )
}

/// A gene table made from another annotation (a receipt that names
/// another file, or files left without one) is made again.
pub(crate) fn clear_stale(paths: &GuidePaths) -> Result<()> {
    if gene_table_kept(paths) || !paths.gene_table.exists() {
        return Ok(());
    }
    for name in GENE_TABLE_FILES.iter().chain([&ATAC_GENE_TABLE_RECEIPT]) {
        let file = paths.gene_table.join(name);
        if file.is_file() {
            fs::remove_file(&file)
                .with_context(|| format!("Could not remove {}.", file.display()))?;
        }
    }
    Ok(())
}

/// Writes the receipt for the gene table the step just made.
pub(crate) fn keep_gene_table(paths: &GuidePaths, project: &Path) -> Result<()> {
    let mut bytes = 0;
    for name in GENE_TABLE_FILES {
        bytes += fs::metadata(paths.gene_table.join(name))
            .with_context(|| format!("The gene table's {name} is missing."))?
            .len();
    }
    let receipt = GeneTableReceipt {
        annotation: paths.annotation.clone(),
        gtf_bytes: fs::metadata(&paths.gtf).map(|meta| meta.len()).unwrap_or(0),
        built_on: record::today(),
        built_by: project
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
        bytes,
    };
    crate::files::write_atomic(
        &paths.gene_table.join(ATAC_GENE_TABLE_RECEIPT),
        &serde_json::to_vec_pretty(&receipt)?,
    )?;
    Ok(())
}

/// ChIP-seq's paragraph on finding the peaks (`docs/design/chip-cut-plan.md`,
/// section 10's Report): the method, the pipeline and its commit, sharp or
/// wide peaks (with ENCODE's looser cut-off for a wide mark, Q1110), each
/// sample's control, the problem-region list, own size, and Read quality's
/// numbers. The Guide steps after it add their own.
pub(crate) fn chip_methods(
    analysis: &sandhill_proto::GuidedAnalysis,
    done: &[&sandhill_proto::GuidedStep],
) -> Option<String> {
    use sandhill_proto::GuidedStepId;
    if analysis.chip().is_some_and(|chip| chip.method.is_cut()) {
        return cut_methods(analysis, done);
    }
    let peaks = done
        .iter()
        .find(|step| step.id == GuidedStepId::FindPeaks)?;
    let pipeline = analysis.reads.as_ref()?.pipeline.as_deref()?;
    let atac = pipeline.atac.as_ref()?;
    let chip = analysis.chip()?;
    let accession = |label: &str| {
        atac.reference_files
            .iter()
            .find(|file| file.label == label)
            .and_then(|file| Path::new(&file.path).file_name())
            .map(|name| {
                let name = name.to_string_lossy();
                name.split('.').next().unwrap_or(&name).to_owned()
            })
    };
    let container = pipeline
        .container
        .as_ref()
        .map(|container| format!(" with {}", container.kind.name()))
        .unwrap_or_default();
    let reference = &pipeline.reference;
    let antibody = if chip.antibody.is_empty() {
        "the antibody".to_owned()
    } else {
        chip.antibody.clone()
    };
    let (shape, macs) = if chip.target.narrow() {
        ("sharp peaks", "narrow peaks")
    } else {
        (
            "wide peaks",
            "broad peaks at a p-value cut-off of 0.01, as ENCODE's for wide marks",
        )
    };
    let mut text = format!(
        "{} peaks of {antibody} ({}) were found with {} {} at commit {} on Nextflow {}{container}, with nf-core's default settings and {shape}, leaving out deepTools' profile figures: reads were trimmed with Trim Galore, aligned with BWA {} to GENCODE {} ({}), duplicates were marked with Picard",
        chip.method.label(),
        chip.target.label().to_ascii_lowercase(),
        pipeline.name,
        pipeline.release,
        pipeline.commit.get(..7).unwrap_or(&pipeline.commit),
        pipeline.nextflow_version,
        atac.bwa_version,
        reference.release,
        reference.genome,
    );
    text.push_str(&match accession("Problem regions") {
        Some(list) => format!(", reads in the problem regions ({list}) were removed"),
        None => ", no problem-region list was used".into(),
    });
    let controls: Vec<String> = atac
        .samples
        .iter()
        .filter(|sample| !sample.assignment.is_control())
        .filter_map(|sample| {
            Some(format!(
                "{} against {}",
                sample.assignment.sample,
                sample.assignment.control.as_deref()?
            ))
        })
        .collect();
    let quality = done
        .iter()
        .find(|step| step.id == GuidedStepId::ReadQuality)
        .and_then(|step| {
            serde_json::from_value::<sandhill_proto::AtacQuality>(step.facts.clone()).ok()
        });
    // Read pairs are counted as fragments, as Read quality says them.
    let unit = if quality.as_ref().is_some_and(|q| {
        q.samples
            .iter()
            .filter(|s| s.control.is_none())
            .all(|s| s.paired)
            && !q.samples.is_empty()
    }) {
        "usable fragments"
    } else {
        "usable reads"
    };
    text.push_str(&format!(
        ", and MACS3 found each sample's {macs} against its control ({}), with an effective genome size of {}. The samples' peaks were merged into {} peaks{}, counted with featureCounts in each sample; the controls were not counted. Samples were compared by their own size ({unit}), with no spike-in.",
        controls.join("; "),
        crate::quick::run::thousands(atac.macs_gsize),
        crate::quick::run::thousands(atac.outputs.region_count as u64),
        // Q1167: a wide mark keeps the peaks two replicates of a group share.
        if !chip.target.narrow() && sandhill_proto::every_group_replicated(&atac.samples) {
            ", keeping those two replicates of a group share"
        } else {
            ""
        },
    ));
    text.push_str(&format!(
        " Read quality was judged by ENCODE's ChIP-seq standards: {unit}, the share of not-duplicates, reads in peaks, and the strand cross-correlation's NSC and RSC from phantompeakqualtools",
    ));
    if let Some(quality) = quality {
        let samples: Vec<&sandhill_proto::AtacQualitySample> = quality
            .samples
            .iter()
            .filter(|sample| sample.control.is_none())
            .collect();
        let range = |values: Vec<f64>, said: &dyn Fn(f64) -> String| {
            let low = values.iter().copied().reduce(f64::min)?;
            let high = values.iter().copied().reduce(f64::max)?;
            Some(if said(low) == said(high) {
                said(low)
            } else {
                format!("{} to {}", said(low), said(high))
            })
        };
        let millions = |n: f64| format!("{:.1} million", n / 1e6);
        let percent = |n: f64| format!("{:.1}%", n * 100.0);
        let plain = |n: f64| format!("{n:.2}");
        let mut said = Vec::new();
        if let Some(r) = range(
            samples
                .iter()
                .filter_map(|s| s.usable_fragments.map(|n| n as f64))
                .collect(),
            &millions,
        ) {
            said.push(format!("{r} {unit}"));
        }
        if let Some(r) = range(samples.iter().filter_map(|s| s.frip).collect(), &percent) {
            said.push(format!("{r} of reads in peaks"));
        }
        if let Some(r) = range(samples.iter().filter_map(|s| s.nsc).collect(), &plain) {
            said.push(format!("NSC {r}"));
        }
        if let Some(r) = range(samples.iter().filter_map(|s| s.rsc).collect(), &plain) {
            said.push(format!("RSC {r}"));
        }
        if said.is_empty() {
            text.push('.');
        } else {
            text.push_str(&format!("; the samples had {}.", said.join(", ")));
        }
    } else {
        text.push('.');
    }
    for left in &peaks.left_out {
        text.push_str(&format!(
            " {} was left out: {}",
            left.sample,
            left.reason.trim()
        ));
        if !left.reason.trim_end().ends_with('.') {
            text.push('.');
        }
    }
    Some(text)
}

/// CUT&RUN's and CUT&Tag's paragraph (section 10 of the plan): the method,
/// nf-core/cutandrun and its commit, Bowtie2, the CUT&RUN suspect list,
/// SEACR against each sample's IgG or without one, the scaling, Sandhill's
/// count and Read quality's numbers for the samples.
fn cut_methods(
    analysis: &sandhill_proto::GuidedAnalysis,
    done: &[&sandhill_proto::GuidedStep],
) -> Option<String> {
    use sandhill_proto::GuidedStepId;
    let peaks = done
        .iter()
        .find(|step| step.id == GuidedStepId::FindPeaks)?;
    let pipeline = analysis.reads.as_ref()?.pipeline.as_deref()?;
    let atac = pipeline.atac.as_ref()?;
    let chip = analysis.chip()?;
    let container = pipeline
        .container
        .as_ref()
        .map(|container| format!(" with {}", container.kind.name()))
        .unwrap_or_default();
    let reference = &pipeline.reference;
    let antibody = if chip.antibody.is_empty() {
        "the antibody".to_owned()
    } else {
        chip.antibody.clone()
    };
    let spike = chip.spike_in == sandhill_proto::ChipSpikeIn::EColi;
    // nf-core/cutandrun removes duplicates from the controls only by
    // default; with Input DNA, MACS2 finds the peaks (Q1229).
    let igg = atac
        .samples
        .iter()
        .any(|sample| sample.assignment.is_control());
    let macs2 = sandhill_proto::CutCaller::of(atac.samples.iter().map(|s| &s.assignment))
        == Some(sandhill_proto::CutCaller::Macs2);
    let control_word = if macs2 { "Input DNA" } else { "IgG" };
    let duplicates = if igg {
        format!("marked with Picard and removed from the {control_word} only")
    } else {
        "marked with Picard and kept".to_owned()
    };
    let mut text = format!(
        "{} peaks of {antibody} ({}) were found with {} {} at commit {} on Nextflow {}{container}, with nf-core's default settings, leaving out its deepTools heat maps: reads were trimmed with Trim Galore, aligned with Bowtie2 {} to GENCODE {} ({}), duplicates were {duplicates}, reads in the CUT&RUN suspect list (Nordin and others, 2023) were removed",
        chip.method.label(),
        chip.target.label().to_ascii_lowercase(),
        pipeline.name,
        pipeline.release,
        pipeline.commit.get(..7).unwrap_or(&pipeline.commit),
        pipeline.nextflow_version,
        atac.bwa_version,
        reference.release,
        reference.genome,
    );
    let controls: Vec<String> = atac
        .samples
        .iter()
        .filter(|sample| !sample.assignment.is_control())
        .filter_map(|sample| {
            Some(format!(
                "{} against {}",
                sample.assignment.sample,
                sample.assignment.control.as_deref()?
            ))
        })
        .collect();
    text.push_str(&if controls.is_empty() {
        ", and SEACR 1.3 kept each sample's strongest 5% of signal as its peaks, with no IgG".to_owned()
    } else if macs2 {
        // Q1235: broad peaks for a broad histone mark, as ChIP-seq's.
        let shape = if chip.target.narrow() {
            "narrow peaks against its Input DNA"
        } else {
            "broad peaks against its Input DNA"
        };
        format!(
            ", and MACS2 2.2.7.1 found each sample's {shape} ({}; q below 0.01{}, duplicates kept, nf-core's settings)",
            controls.join("; "),
            if chip.target.narrow() { "" } else { ", broad cutoff 0.1" }
        )
    } else if spike {
        format!(
            ", and SEACR 1.3 found each sample's peaks with its stringent setting against its IgG ({})",
            controls.join("; ")
        )
    } else {
        format!(
            ", and SEACR 1.3 found each sample's peaks with its stringent setting against half its IgG's signal ({}; nf-core's igg_scale_factor 0.5)",
            controls.join("; ")
        )
    });
    text.push_str(if spike {
        ". Each library was scaled by its read pairs aligned to the E. coli K-12 MG1655 genome (NCBI RefSeq GCF_000005845.2), 10,000 divided by them."
    } else {
        ". Each library was scaled by its own size, per million fragments."
    });
    text.push_str(&format!(
        " The samples' peaks were merged into {} peaks, in which Sandhill counted each sample's fragments with featureCounts (subread 2.1.1; -F SAF -O --fracOverlap 0.2 -p --countReadPairs){}. Samples were compared by their own size (usable fragments).",
        crate::quick::run::thousands(atac.outputs.region_count as u64),
        if controls.is_empty() {
            ""
        } else if macs2 {
            "; the Input DNA was not counted"
        } else {
            "; the IgG were not counted"
        },
    ));
    text.push_str(
        " Read quality followed the advice of the method's authors, the makers of the kits and nf-core: the share aligned, duplicates, usable fragments, the share of fragments under 120 bases and of fragments in peaks",
    );
    let quality = done
        .iter()
        .find(|step| step.id == GuidedStepId::ReadQuality)
        .and_then(|step| {
            serde_json::from_value::<sandhill_proto::AtacQuality>(step.facts.clone()).ok()
        });
    if let Some(quality) = quality {
        let samples: Vec<&sandhill_proto::AtacQualitySample> = quality
            .samples
            .iter()
            .filter(|sample| sample.control.is_none())
            .collect();
        let range = |values: Vec<f64>, said: &dyn Fn(f64) -> String| {
            let low = values.iter().copied().reduce(f64::min)?;
            let high = values.iter().copied().reduce(f64::max)?;
            Some(if said(low) == said(high) {
                said(low)
            } else {
                format!("{} to {}", said(low), said(high))
            })
        };
        let millions = |n: f64| format!("{:.1} million", n / 1e6);
        let percent = |n: f64| format!("{:.1}%", n * 100.0);
        let whole = |n: f64| crate::quick::run::thousands(n as u64);
        let mut said = Vec::new();
        if let Some(r) = range(
            samples
                .iter()
                .filter_map(|s| s.usable_fragments.map(|n| n as f64))
                .collect(),
            &millions,
        ) {
            said.push(format!("{r} usable fragments"));
        }
        if let Some(r) = range(samples.iter().filter_map(|s| s.frip).collect(), &percent) {
            said.push(format!("{r} of fragments in peaks"));
        }
        if let Some(r) = range(
            samples.iter().filter_map(|s| s.under_120).collect(),
            &percent,
        ) {
            said.push(format!("{r} of fragments under 120 bases"));
        }
        if spike
            && let Some(r) = range(
                samples
                    .iter()
                    .filter_map(|s| s.spike_in_reads.map(|n| n as f64))
                    .collect(),
                &whole,
            )
        {
            said.push(format!("{r} E. coli read pairs"));
        }
        if said.is_empty() {
            text.push('.');
        } else {
            text.push_str(&format!("; the samples had {}.", said.join(", ")));
        }
    } else {
        text.push('.');
    }
    for left in &peaks.left_out {
        text.push_str(&format!(
            " {} was left out: {}",
            left.sample,
            left.reason.trim()
        ));
        if !left.reason.trim_end().ends_with('.') {
            text.push('.');
        }
    }
    Some(text)
}

/// The report's paragraph on finding the peaks, from the record: the pinned
/// pipeline and its settings, BWA, the reference and its two small files,
/// the effective genome size, Read quality's marks and the samples left
/// out. The Guide steps after it add their own.
pub(crate) fn methods(
    analysis: &sandhill_proto::GuidedAnalysis,
    done: &[&sandhill_proto::GuidedStep],
) -> Option<String> {
    use sandhill_proto::GuidedStepId;
    let peaks = done
        .iter()
        .find(|step| step.id == GuidedStepId::FindPeaks)?;
    let pipeline = analysis.reads.as_ref()?.pipeline.as_deref()?;
    let atac = pipeline.atac.as_ref()?;
    let accession = |label: &str| {
        atac.reference_files
            .iter()
            .find(|file| file.label == label)
            .and_then(|file| Path::new(&file.path).file_name())
            .map(|name| {
                let name = name.to_string_lossy();
                name.split('.').next().unwrap_or(&name).to_owned()
            })
    };
    let container = pipeline
        .container
        .as_ref()
        .map(|container| format!(" with {}", container.kind.name()))
        .unwrap_or_default();
    let reference = &pipeline.reference;
    // A run from 2026-12-12 on leaves out deepTools' matrix over gene
    // bodies (`files::NO_GENE_BODY_MATRIX`); an earlier run made it.
    let profile = if atac.gene_profile_skipped {
        ", leaving out deepTools' gene-body profile"
    } else {
        ""
    };
    let mut text = format!(
        "The peaks were found with {} {} at commit {} on Nextflow {}{container}, with nf-core's default settings and narrow peaks{profile}: reads were trimmed with Trim Galore, aligned with BWA {} to GENCODE {} ({}), duplicates were marked with Picard",
        pipeline.name,
        pipeline.release,
        pipeline.commit.get(..7).unwrap_or(&pipeline.commit),
        pipeline.nextflow_version,
        atac.bwa_version,
        reference.release,
        reference.genome,
    );
    text.push_str(&match accession("Problem regions") {
        Some(list) => format!(", reads in the problem regions ({list}) were removed"),
        None => ", no problem-region list was used".into(),
    });
    text.push_str(&format!(
        ", and MACS3 found each sample's peaks with an effective genome size of {}. Every sample's peaks were merged into {} consensus regions, counted with featureCounts.",
        crate::quick::run::thousands(atac.macs_gsize),
        crate::quick::run::thousands(atac.outputs.region_count as u64),
    ));
    text.push_str(" Read quality was judged by ENCODE's ATAC-seq standards");
    text.push_str(&match accession("Gene starts") {
        Some(starts) => format!(
            "; TSS enrichment was computed as ENCODE's ATAC-seq pipeline 1.8.0 does, on the gene starts {starts}."
        ),
        None => ".".into(),
    });
    for left in &peaks.left_out {
        text.push_str(&format!(
            " {} was left out: {}",
            left.sample,
            left.reason.trim()
        ));
        if !left.reason.trim_end().ends_with('.') {
            text.push('.');
        }
    }
    Some(text)
}
