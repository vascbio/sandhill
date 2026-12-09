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
        genome: atac
            .outputs
            .genome
            .as_ref()
            .map(|genome| genome.path.clone()),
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
    let mut text = format!(
        "The peaks were found with {} {} at commit {} on Nextflow {}{container}, with nf-core's default settings and narrow peaks: reads were trimmed with Trim Galore, aligned with BWA {} to GENCODE {} ({}), duplicates were marked with Picard",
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
