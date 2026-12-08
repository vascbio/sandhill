//! The Signal tab's gene file kept with the reference: made once per
//! release from the run's own annotation, beside Nearby genes' gene table,
//! with the same lock and the same kind of receipt (question 788's
//! answer), and read into memory once for the windows and the gene field
//! (`docs/design/done/genome-browser-plan.md`, section 4).

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use anyhow::{Context, Result};
use sandhill_proto::{
    ATAC_GENE_TABLE_RECEIPT, SIGNAL_GENE_DIR, SIGNAL_MAX_FOUND, SIGNAL_MAX_GENES, SignalFound,
    SignalGene, SignalGeneFile, SignalGenes,
};

use super::genes::{self, Gene};
use crate::quick::reads::pipeline::atac_guide::{self, GeneTableReceipt};

/// Where an analysis's gene file goes and what it is made from.
pub struct Place {
    pub folder: PathBuf,
    pub gtf: PathBuf,
    /// The annotation's file name, as the run's record gives it.
    pub annotation: String,
    /// "GENCODE 50".
    pub label: String,
}

impl Place {
    pub fn file(&self) -> PathBuf {
        self.folder.join(genes::FILE)
    }
}

/// The gene file's place for the ATAC-seq analysis in `project`: the
/// reference release folder of the annotation its run used.
pub fn place(project: &Path) -> Result<Place> {
    let paths = atac_guide::paths(project)?;
    let release = paths
        .gene_table
        .parent()
        .context("The reference has no release folder.")?;
    let analysis = crate::quick::guided::read(project)?;
    let label = analysis
        .reads
        .as_ref()
        .and_then(|reads| reads.pipeline.as_deref())
        .map(|pipeline| annotation_label(&pipeline.reference.release))
        .unwrap_or_else(|| "the run's annotation".into());
    Ok(Place {
        folder: release.join(SIGNAL_GENE_DIR),
        gtf: paths.gtf,
        annotation: paths.annotation,
        label,
    })
}

/// "GENCODE 50" for a GENCODE release number, the release as given
/// otherwise.
pub fn annotation_label(release: &str) -> String {
    if !release.is_empty() && release.chars().all(|c| c.is_ascii_digit()) {
        format!("GENCODE {release}")
    } else {
        release.to_owned()
    }
}

/// "GENCODE 50" from the annotation's file name
/// (`gencode.v50.primary_assembly.annotation.gtf.gz`, or a link to it),
/// for a gene file listed without its analysis; the file's name
/// otherwise.
pub fn label_of_annotation(annotation: &str) -> String {
    let name = annotation.rsplit('/').next().unwrap_or(annotation).trim();
    name.to_ascii_lowercase()
        .strip_prefix("gencode.v")
        .and_then(|rest| rest.split('.').next())
        .filter(|release| !release.is_empty())
        .map(|release| format!("GENCODE {}", release.to_ascii_uppercase()))
        .unwrap_or_else(|| name.to_owned())
}

/// Forgets the gene file at `path` read into memory (it was removed).
pub fn forget(path: &Path) {
    let mut read = READ.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    read.retain(|kept| kept.path != path);
}

/// The gene file's state for `signal_describe`.
pub fn state(project: &Path) -> SignalGeneFile {
    match place(project) {
        Ok(place) => SignalGeneFile {
            ready: is_kept(&place),
            annotation: place.label,
            error: None,
        },
        Err(error) => SignalGeneFile {
            annotation: String::new(),
            ready: false,
            error: Some(format!("{error:#}")),
        },
    }
}

/// Whether the folder keeps a gene file made from this annotation.
fn is_kept(place: &Place) -> bool {
    atac_guide::receipt(&place.folder).is_some_and(|saved| {
        saved.annotation == place.annotation
            && fs::metadata(&place.gtf).map_or(0, |meta| meta.len()) == saved.gtf_bytes
    }) && place.file().is_file()
}

/// Makes the gene file when it isn't kept, holding the release's lock
/// for it so a second analysis waits and then finds it made.
fn make_if_needed(place: &Place, project: &Path) -> Result<()> {
    if is_kept(place) {
        return Ok(());
    }
    fs::create_dir_all(&place.folder)
        .with_context(|| format!("Could not make {}.", place.folder.display()))?;
    let _lock = atac_guide::gene_table_lock(&place.folder)
        .with_context(|| format!("Could not lock {}.", place.folder.display()))?;
    if is_kept(place) {
        return Ok(());
    }
    let made = genes::make(&place.gtf, &place.file())?;
    let receipt = GeneTableReceipt {
        annotation: place.annotation.clone(),
        gtf_bytes: fs::metadata(&place.gtf).map(|meta| meta.len()).unwrap_or(0),
        built_on: crate::quick::design::today(),
        built_by: project
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
        bytes: made.bytes,
    };
    crate::files::write_atomic(
        &place.folder.join(ATAC_GENE_TABLE_RECEIPT),
        &serde_json::to_vec_pretty(&receipt)?,
    )?;
    Ok(())
}

/// A gene file read into memory: the genes in the file's order (by
/// chromosome and start), each chromosome's run of them with its longest
/// gene, and the names sorted for the field.
pub struct Index {
    path: PathBuf,
    size: u64,
    modified: Option<SystemTime>,
    genes: Vec<Gene>,
    chromosomes: HashMap<String, Run>,
    names: Vec<(String, usize)>,
}

#[derive(Debug, Clone, Copy)]
struct Run {
    from: usize,
    to: usize,
    longest: u32,
}

impl Index {
    pub fn new(genes: Vec<Gene>) -> Self {
        let mut genes = genes;
        genes.sort_by(|a, b| {
            (&a.chromosome, a.start, a.end, &a.id).cmp(&(&b.chromosome, b.start, b.end, &b.id))
        });
        let mut chromosomes: HashMap<String, Run> = HashMap::new();
        for (at, gene) in genes.iter().enumerate() {
            let run = chromosomes.entry(gene.chromosome.clone()).or_insert(Run {
                from: at,
                to: at,
                longest: 0,
            });
            run.to = at + 1;
            run.longest = run.longest.max(gene.end.saturating_sub(gene.start));
        }
        let mut names: Vec<(String, usize)> = genes
            .iter()
            .enumerate()
            .map(|(at, gene)| (gene.name.to_lowercase(), at))
            .collect();
        names.sort();
        Index {
            path: PathBuf::new(),
            size: 0,
            modified: None,
            genes,
            chromosomes,
            names,
        }
    }

    /// The genes overlapping `start..end` of `chromosome`, in order of
    /// start, at most `limit`; protein-coding ones only with
    /// `coding_only`. Says whether more were left out.
    pub fn window(
        &self,
        chromosome: &str,
        start: u32,
        end: u32,
        coding_only: bool,
        limit: usize,
    ) -> (Vec<&Gene>, bool) {
        let Some(run) = self.chromosomes.get(chromosome) else {
            return (Vec::new(), false);
        };
        let genes = &self.genes[run.from..run.to];
        // No gene starting before this can reach the window.
        let earliest = start.saturating_sub(run.longest);
        let first = genes.partition_point(|gene| gene.start < earliest);
        let mut found = Vec::new();
        let mut more = false;
        for gene in &genes[first..] {
            if gene.start >= end {
                break;
            }
            if gene.end <= start || (coding_only && gene.kind != "protein_coding") {
                continue;
            }
            if found.len() == limit {
                more = true;
                break;
            }
            found.push(gene);
        }
        (found, more)
    }

    /// What the gene field finds for `text`: a gene id (with or without
    /// its version), or the genes whose name starts with it in any case,
    /// exact names first, then shorter names, at most `limit`.
    pub fn find(&self, text: &str, limit: usize) -> Vec<&Gene> {
        let text = text.trim();
        if text.is_empty() {
            return Vec::new();
        }
        let by_id: Vec<&Gene> = self
            .genes
            .iter()
            .filter(|gene| {
                gene.id.eq_ignore_ascii_case(text)
                    || gene
                        .id
                        .split('.')
                        .next()
                        .is_some_and(|stem| stem.eq_ignore_ascii_case(text))
            })
            .take(limit)
            .collect();
        if !by_id.is_empty() {
            return by_id;
        }
        let lower = text.to_lowercase();
        let first = self
            .names
            .partition_point(|(name, _)| name.as_str() < lower.as_str());
        let mut found: Vec<(&str, usize)> = self.names[first..]
            .iter()
            .take_while(|(name, _)| name.starts_with(&lower))
            .map(|(name, at)| (name.as_str(), *at))
            .collect();
        found.sort_by_key(|(name, at)| (*name != lower, name.len(), *name, *at));
        found
            .into_iter()
            .take(limit)
            .map(|(_, at)| &self.genes[at])
            .collect()
    }
}

/// The gene files read, one per release in use.
static READ: Mutex<Vec<Arc<Index>>> = Mutex::new(Vec::new());
const KEPT_READ: usize = 2;

/// The analysis's gene file, made first when needed, read once and kept
/// in memory while the file stays as it was.
pub fn index(project: &Path) -> Result<Arc<Index>> {
    let place = place(project)?;
    make_if_needed(&place, project)?;
    let path = place.file();
    let meta =
        fs::metadata(&path).with_context(|| format!("Could not read {}.", path.display()))?;
    let (size, modified) = (meta.len(), meta.modified().ok());
    {
        let read = READ.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(index) = read
            .iter()
            .find(|index| index.path == path && index.size == size && index.modified == modified)
        {
            return Ok(index.clone());
        }
    }
    let text =
        fs::read_to_string(&path).with_context(|| format!("Could not read {}.", path.display()))?;
    let mut index = Index::new(genes::read(&text)?);
    index.path = path.clone();
    index.size = size;
    index.modified = modified;
    let index = Arc::new(index);
    let mut read = READ.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    read.retain(|kept| kept.path != path);
    read.push(index.clone());
    if read.len() > KEPT_READ {
        read.remove(0);
    }
    Ok(index)
}

/// Answers [`sandhill_proto::Call::SignalGenes`].
pub fn genes_in(
    project: &Path,
    chromosome: &str,
    start: u32,
    end: u32,
    coding_only: bool,
) -> Result<SignalGenes> {
    let index = index(project)?;
    let (genes, more) = index.window(chromosome, start, end, coding_only, SIGNAL_MAX_GENES);
    Ok(SignalGenes {
        genes: genes.into_iter().map(drawn).collect(),
        more,
    })
}

/// Answers [`sandhill_proto::Call::SignalFindGene`].
pub fn find(project: &Path, text: &str) -> Result<Vec<SignalFound>> {
    let index = index(project)?;
    Ok(index
        .find(text, SIGNAL_MAX_FOUND)
        .into_iter()
        .map(|gene| SignalFound {
            name: gene.name.clone(),
            id: gene.id.clone(),
            chromosome: gene.chromosome.clone(),
            start: gene.start,
            end: gene.end,
            strand: gene.strand.to_string(),
        })
        .collect())
}

fn drawn(gene: &Gene) -> SignalGene {
    SignalGene {
        name: gene.name.clone(),
        id: gene.id.clone(),
        kind: gene.kind.clone(),
        start: gene.start,
        end: gene.end,
        strand: gene.strand.to_string(),
        exons: gene.exons.clone(),
        coding: gene.coding,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn gene(chromosome: &str, start: u32, end: u32, name: &str, kind: &str) -> Gene {
        Gene {
            chromosome: chromosome.into(),
            start,
            end,
            strand: '+',
            id: format!("ENSG{start:011}.3"),
            name: name.into(),
            kind: kind.into(),
            transcript: format!("ENST{start:011}.1"),
            exons: vec![(start, end)],
            coding: None,
        }
    }

    #[test]
    fn the_field_finds_ids_and_names_exact_first() {
        let index = Index::new(vec![
            gene("chr19", 50_854_914, 50_860_767, "KLK3", "protein_coding"),
            gene("chr19", 50_819_000, 50_820_000, "KLK33", "lncRNA"),
            gene("chr19", 50_861_000, 50_870_000, "KLK2", "protein_coding"),
            gene("chr21", 41_464_295, 41_531_116, "TMPRSS2", "protein_coding"),
        ]);
        let names = |text: &str| -> Vec<String> {
            index
                .find(text, 12)
                .into_iter()
                .map(|g| g.name.clone())
                .collect()
        };
        assert_eq!(names("klk3"), ["KLK3", "KLK33"]);
        assert_eq!(names("KLK"), ["KLK2", "KLK3", "KLK33"]);
        assert_eq!(names("TMP"), ["TMPRSS2"]);
        assert!(names("FKBP5").is_empty());
        assert_eq!(names("ENSG00050854914"), ["KLK3"]);
        assert_eq!(names("ensg00050854914.3"), ["KLK3"]);
        assert!(names("  ").is_empty());
    }

    #[test]
    fn far_out_only_protein_coding_genes_come() {
        let index = Index::new(vec![
            gene("chr19", 100, 200, "A", "protein_coding"),
            gene("chr19", 150, 400, "B", "lncRNA"),
        ]);
        let (found, more) = index.window("chr19", 0, 1000, true, 10);
        assert_eq!(found.len(), 1);
        assert!(!more);
        let (found, more) = index.window("chr19", 0, 1000, false, 1);
        assert_eq!(found.len(), 1);
        assert!(more);
        assert!(index.window("chrX", 0, 1000, false, 10).0.is_empty());
    }

    #[test]
    fn gencode_releases_are_named() {
        assert_eq!(annotation_label("50"), "GENCODE 50");
        assert_eq!(annotation_label("M37"), "M37");
        assert_eq!(
            label_of_annotation("gencode.v50.primary_assembly.annotation.gtf.gz"),
            "GENCODE 50"
        );
        assert_eq!(
            label_of_annotation(
                "https://ftp.ebi.ac.uk/pub/databases/gencode/Gencode_mouse/release_M37/gencode.vM37.primary_assembly.annotation.gtf.gz"
            ),
            "GENCODE M37"
        );
        assert_eq!(label_of_annotation("own.gtf"), "own.gtf");
    }

    proptest! {
        /// The genes a window answers are exactly those that overlap it,
        /// in order of start, whatever the genes' lengths.
        #[test]
        fn a_window_answers_exactly_the_genes_that_overlap_it(
            spans in proptest::collection::vec((0u32..5_000, 1u32..3_000, any::<bool>()), 0..60),
            start in 0u32..9_000,
            width in 1u32..4_000,
        ) {
            let genes: Vec<Gene> = spans
                .iter()
                .enumerate()
                .map(|(i, (s, w, coding))| {
                    let mut g = gene(
                        if i % 5 == 0 { "chr2" } else { "chr1" },
                        *s,
                        s + w,
                        &format!("G{i}"),
                        if *coding { "protein_coding" } else { "lncRNA" },
                    );
                    g.id = format!("ENSG{i:011}.1");
                    g
                })
                .collect();
            let index = Index::new(genes.clone());
            let end = start + width;
            for coding_only in [false, true] {
                let (found, more) = index.window("chr1", start, end, coding_only, usize::MAX);
                prop_assert!(!more);
                let mut want: Vec<&Gene> = genes
                    .iter()
                    .filter(|g| {
                        g.chromosome == "chr1"
                            && g.start < end
                            && g.end > start
                            && (!coding_only || g.kind == "protein_coding")
                    })
                    .collect();
                want.sort_by_key(|g| (g.start, g.end, g.id.clone()));
                prop_assert_eq!(
                    found.iter().map(|g| &g.id).collect::<Vec<_>>(),
                    want.iter().map(|g| &g.id).collect::<Vec<_>>()
                );
            }
        }
    }
}
