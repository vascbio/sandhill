//! Select annotated genes and prepare their exons for a gene-expression index.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufRead, BufWriter, Write};
use std::path::Path;

use anyhow::{Context, Result, ensure};
use flate2::{Compression, write::GzEncoder};
use sandhill_proto::{ReadsOrganism, ReadsReferenceOrigin, ReadsReferenceUsed};

use super::annotation::{attribute, fasta, text};

fn gene_type_kept(kind: &str, gencode: bool) -> bool {
    if !gencode {
        // Ensembl describes these older categories under long noncoding RNA.
        if matches!(
            kind,
            "lincRNA"
                | "antisense"
                | "antisense_RNA"
                | "3prime_overlapping_ncRNA"
                | "sense_intronic"
                | "sense_overlapping"
                | "macro_lncRNA"
                | "bidirectional_promoter_lncRNA"
        ) {
            return true;
        }
    }
    matches!(
        kind,
        "protein_coding"
            | "protein_coding_LoF"
            | "lncRNA"
            | "IG_C_gene"
            | "IG_D_gene"
            | "IG_J_gene"
            | "IG_LV_gene"
            | "IG_V_gene"
            | "IG_V_pseudogene"
            | "IG_J_pseudogene"
            | "IG_C_pseudogene"
            | "TR_C_gene"
            | "TR_D_gene"
            | "TR_J_gene"
            | "TR_V_gene"
            | "TR_V_pseudogene"
            | "TR_J_pseudogene"
    )
}

// GRCh38 pseudoautosomal regions on Y. From GENCODE 44 onward,
// a duplicate can have a distinct ID and no PAR tag.
fn duplicate_y_par(contig: &str, start: &str, end: &str) -> bool {
    if contig != "chrY" {
        return false;
    }
    let (Ok(start), Ok(end)) = (start.parse::<u64>(), end.parse::<u64>()) else {
        return false;
    };
    [(10_001, 2_781_479), (56_887_903, 57_217_415)]
        .into_iter()
        .any(|(first, last)| start <= last && end >= first)
}

#[derive(Clone, Copy)]
enum Selection {
    HumanGencode,
    MouseGencode,
    Ensembl,
    Files,
}

impl Selection {
    fn for_reference(reference: &ReadsReferenceUsed) -> Self {
        match reference.origin {
            ReadsReferenceOrigin::Gencode if reference.organism == ReadsOrganism::Human => {
                Self::HumanGencode
            }
            ReadsReferenceOrigin::Gencode => Self::MouseGencode,
            ReadsReferenceOrigin::Ensembl { .. } => Self::Ensembl,
            ReadsReferenceOrigin::Files { .. } => Self::Files,
        }
    }

    fn keep(self, kind: Option<&str>) -> bool {
        let gencode = matches!(self, Self::HumanGencode | Self::MouseGencode);
        // Custom annotations can omit a type. Ensembl and GENCODE are typed.
        kind.map_or(matches!(self, Self::Files), |kind| {
            gene_type_kept(kind, gencode)
        })
    }
}

#[derive(Default)]
struct Gene {
    symbol: Option<String>,
    kind: Option<String>,
    duplicate: bool,
}

struct Transcript {
    gene: String,
    contig: String,
    strand: String,
    kind: Option<String>,
    excluded: bool,
    has_exons: bool,
}

fn choose(
    policy: Selection,
    genome: &Path,
    gtf: &Path,
    check: &dyn Fn() -> Result<()>,
) -> Result<Selected> {
    let mut contigs = HashMap::new();
    fasta(genome, false, check, |name, length, _| {
        contigs.insert(name.to_owned(), length);
        Ok(())
    })?;

    let human_gencode = matches!(policy, Selection::HumanGencode);
    let mut genes = HashMap::<String, Gene>::new();
    let mut transcripts = HashMap::new();
    visit(gtf, check, |_row, fields| {
        let Some(
            [
                contig,
                _,
                feature @ ("gene" | "transcript" | "exon"),
                start,
                end,
                _,
                strand,
                _,
                attrs,
            ],
        ) = fields
        else {
            return Ok(());
        };
        let Some(&length) = contigs.get(contig) else {
            return Ok(());
        };
        let id = attribute(attrs, "gene_id").context("A GTF feature has no gene ID.")?;
        let gene = genes.entry(id.to_owned()).or_default();
        if let Some(symbol) = attribute(attrs, "gene_name")
            && (feature == "gene" || gene.symbol.is_none())
        {
            gene.symbol = Some(symbol.to_owned());
        }
        if let Some(kind) =
            attribute(attrs, "gene_type").or_else(|| attribute(attrs, "gene_biotype"))
            && (feature == "gene" || gene.kind.is_none())
        {
            gene.kind = Some(kind.to_owned());
        }
        if feature == "gene" {
            gene.duplicate |= human_gencode && duplicate_y_par(contig, start, end);
            return Ok(());
        }
        let tx_id =
            attribute(attrs, "transcript_id").context("A GTF feature has no transcript ID.")?;
        let transcript = transcripts
            .entry(tx_id.to_owned())
            .or_insert_with(|| Transcript {
                gene: id.to_owned(),
                contig: contig.to_owned(),
                strand: strand.to_owned(),
                kind: None,
                excluded: false,
                has_exons: false,
            });
        ensure!(
            transcript.gene == id && transcript.contig == contig && transcript.strand == strand,
            "Transcript {tx_id} has different genes, sequences or strands in the annotation."
        );
        if let Some(kind) =
            attribute(attrs, "transcript_type").or_else(|| attribute(attrs, "transcript_biotype"))
            && (feature == "transcript" || transcript.kind.is_none())
        {
            transcript.kind = Some(kind.to_owned());
        }
        transcript.excluded |= attrs.split(';').any(|attr| {
            let attr = attr.trim();
            attr == "tag \"readthrough_transcript\""
                || (human_gencode && contig == "chrY" && attr == "tag \"PAR\"")
        });
        if feature == "exon" {
            let coordinates = start.parse::<usize>().ok().zip(end.parse::<usize>().ok());
            ensure!(
                coordinates.is_some_and(|(start, end)| start > 0 && start <= end && end <= length)
                    && matches!(strand, "+" | "-"),
                "Transcript {tx_id} has an exon with invalid coordinates or strand on {contig}. Choose a genome and GTF from the same assembly."
            );
            transcript.has_exons = true;
        }
        Ok(())
    })?;

    let eligible: HashSet<_> = transcripts
        .values()
        .filter(|tx| {
            let gene = &genes[&tx.gene];
            let kind = tx.kind.as_deref().or(match policy {
                Selection::HumanGencode | Selection::MouseGencode => None,
                _ => gene.kind.as_deref(),
            });
            tx.has_exons
                && !tx.excluded
                && !gene.duplicate
                && policy.keep(gene.kind.as_deref())
                && policy.keep(kind)
        })
        .map(|tx| tx.gene.as_str())
        .collect();
    ensure!(
        !eligible.is_empty(),
        "No annotated genes with exons on the genome's sequences qualify for the single-cell index."
    );
    let transcripts = transcripts
        .iter()
        .filter(|(_, tx)| tx.has_exons && !tx.excluded && eligible.contains(tx.gene.as_str()))
        .map(|(id, _)| id.clone())
        .collect();
    let symbols = eligible
        .into_iter()
        .map(|gene| {
            (
                gene.to_owned(),
                genes[gene].symbol.as_deref().unwrap_or(gene).to_owned(),
            )
        })
        .collect();
    Ok(Selected {
        contigs,
        symbols,
        transcripts,
        on_assembly: genes.len(),
    })
}

struct Selected {
    contigs: HashMap<String, usize>,
    symbols: HashMap<String, String>,
    transcripts: HashSet<String>,
    on_assembly: usize,
}

pub(super) fn inspect(genome: &Path, gtf: &Path) -> Result<super::annotation::Counts> {
    let selected = choose(Selection::Files, genome, gtf, &|| Ok(()))?;
    Ok(super::annotation::Counts {
        transcripts: selected.transcripts.len(),
        genes: selected.symbols.len(),
    })
}

fn filter(
    policy: Selection,
    genome: &Path,
    gtf: &Path,
    filtered: &Path,
    symbols: &Path,
    check: &dyn Fn() -> Result<()>,
) -> Result<(usize, usize)> {
    let kept = choose(policy, genome, gtf, check)?;
    let mut selected = GzEncoder::new(BufWriter::new(File::create(filtered)?), Compression::fast());
    visit(gtf, check, |row, fields| {
        if let Some([contig, _, feature, _, _, _, _, _, attrs]) = fields
            && (!kept.contigs.contains_key(contig)
                || attribute(attrs, "gene_id").is_none_or(|id| !kept.symbols.contains_key(id))
                || (feature != "gene"
                    && attribute(attrs, "transcript_id")
                        .is_none_or(|id| !kept.transcripts.contains(id))))
        {
            return Ok(());
        }
        writeln!(selected, "{row}")?;
        Ok(())
    })?;
    selected.finish()?.flush()?;

    let mut names = BufWriter::new(File::create(symbols)?);
    let mut ordered: Vec<_> = kept.symbols.iter().collect();
    ordered.sort_unstable();
    for (id, name) in ordered {
        writeln!(names, "{id}\t{name}")?;
    }
    names.flush()?;
    Ok((kept.symbols.len(), kept.on_assembly))
}

fn visit(
    gtf: &Path,
    check: &dyn Fn() -> Result<()>,
    mut row: impl FnMut(&str, Option<[&str; 9]>) -> Result<()>,
) -> Result<()> {
    for (i, line) in text(gtf)?.lines().enumerate() {
        if i % 4096 == 0 {
            check()?;
        }
        let line = line?;
        let fields = if line.starts_with('#') || line.is_empty() {
            None
        } else {
            let mut fields = line.splitn(9, '\t');
            let cols = std::array::from_fn(|_| fields.next().unwrap_or_default());
            ensure!(
                !cols[8].is_empty(),
                "The GTF needs nine columns at line {}.",
                i + 1
            );
            Some(cols)
        };
        row(&line, fields)?;
    }
    Ok(())
}

// In spliceu mode simpleaf's reference builder derives the transcript and
// gene spans from exons. Keep the full selected GTF alongside the index,
// but give the builder only the rows and attributes it actually reads.
fn compact_annotation(source: &Path, dest: &Path, check: &dyn Fn() -> Result<()>) -> Result<()> {
    let mut writer = GzEncoder::new(BufWriter::new(File::create(dest)?), Compression::fast());
    visit(source, check, |_, fields| {
        let Some(
            [
                contig,
                source,
                "exon",
                start,
                end,
                score,
                strand,
                frame,
                attrs,
            ],
        ) = fields
        else {
            return Ok(());
        };
        write!(
            writer,
            "{contig}\t{source}\texon\t{start}\t{end}\t{score}\t{strand}\t{frame}\t"
        )?;
        for key in ["gene_id", "transcript_id", "gene_name", "exon_number"] {
            if let Some(value) = attribute(attrs, key) {
                write!(writer, "{key} \"{value}\"; ")?;
            }
        }
        writeln!(writer)?;
        Ok(())
    })?;
    writer.finish()?.flush()?;
    Ok(())
}

pub(super) fn build(
    reference: &sandhill_proto::ReadsReferencePlan,
    inputs: &super::annotation::Inputs,
    simpleaf: &Path,
    threads: u32,
    build: &Path,
    check: &dyn Fn() -> Result<()>,
) -> Result<()> {
    let genome = inputs
        .genome
        .as_deref()
        .context("The single-cell index needs a genome FASTA.")?;
    let selected = build.join(super::annotation_name(reference.reference.index));
    let symbols = build.join("genes.tsv");
    let origin = &reference.reference.origin;
    if matches!(origin, ReadsReferenceOrigin::Files { .. }) {
        println!("Selecting genes from your annotation.");
    } else {
        println!("Selecting genes from the {} annotation.", origin.provider());
    }
    let (kept, on_assembly) = filter(
        Selection::for_reference(&reference.reference),
        genome,
        &inputs.annotation,
        &selected,
        &symbols,
        check,
    )
    .map_err(|err| {
        if matches!(
            reference.reference.origin,
            ReadsReferenceOrigin::Files { .. }
        ) {
            let failure = super::failure::reference_input(&format!("{err:#}"));
            return err.context(super::failure::Reported(failure));
        }
        err
    })?;
    println!("Kept {kept} of {on_assembly} annotated genes on the genome's sequences.");
    let prefix = simpleaf
        .parent()
        .context("The simpleaf folder has moved.")?;
    let env = build.join("simpleaf-home");
    std::fs::create_dir(&env)?;
    let setup = super::super::cells::simpleaf_paths(simpleaf, prefix, &env);
    let mut setup = setup;
    ensure!(
        super::super::cells::wait(&mut setup, check)?.success(),
        "Couldn't set up simpleaf for the single-cell index."
    );
    let scratch = build.join("scratch");
    let sort = build.join("sort");
    std::fs::create_dir(&scratch)?;
    std::fs::create_dir(&sort)?;

    let small = small_builder(crate::system::memory().map(|memory| memory.total));
    let threads = build_threads(threads);
    let threads = if small { threads.min(4) } else { threads };
    let sort_memory = if small { "1" } else { "8" };
    let compact = build.join("exons-for-index.gtf.gz");
    compact_annotation(&selected, &compact, check)?;
    let mut start = super::super::cells::command(simpleaf, &env);
    if small {
        start.env("RAYON_NUM_THREADS", threads.to_string());
        start.env("POLARS_MAX_THREADS", threads.to_string());
        start.env("MIMALLOC_PURGE_DELAY", "0");
    }
    start
        .args([
            "index",
            "--ref-type",
            "spliced+unspliced",
            "--ram-limit-gib",
            sort_memory,
            "--rlen",
            "91",
            "--threads",
        ])
        .arg(threads.to_string())
        .arg("--fasta")
        .arg(genome)
        .arg("--gtf")
        .arg(&compact)
        .arg("--output")
        .arg(build)
        .arg("--work-dir")
        .arg(&scratch)
        .arg("--tmp-dir")
        .arg(&sort);
    println!(
        "Building the single-cell index with {threads} threads and {} sort limit.",
        sandhill_proto::with_article(&format!("{sort_memory} GiB"))
    );
    let status = super::super::cells::wait(&mut start, check)?;
    if !status.success() {
        use std::os::unix::process::ExitStatusExt;
        if status.signal() == Some(libc::SIGKILL) {
            return Err(super::failure::Reported(memory_failure()).into());
        }
        anyhow::bail!(
            "Simpleaf couldn't build the single-cell index. Open the job log for details."
        );
    }

    for temporary in [scratch, sort, env, build.join("ref")] {
        if temporary.exists() {
            std::fs::remove_dir_all(temporary)?;
        }
    }
    std::fs::remove_file(compact)?;
    std::fs::rename(symbols, build.join("index/genes.tsv"))?;
    Ok(())
}

pub(super) fn small_builder(memory: Option<u64>) -> bool {
    cfg!(target_os = "macos")
        && memory.is_none_or(|bytes| bytes < super::super::plan::CELL_FAST_BUILD_MEMORY)
}

pub(in crate::quick::reads) fn memory_failure() -> sandhill_proto::ReadsFailure {
    super::failure::issue(
        sandhill_proto::ReadsFailureKind::Memory,
        None,
        None,
        "Simpleaf ran out of memory while building the single-cell index.",
        "Count on a device with more memory.",
        &[sandhill_proto::ReadsAction::OtherDevice],
    )
}

fn build_threads(requested: u32) -> u32 {
    #[cfg(target_os = "macos")]
    if let Ok(output) = std::process::Command::new("/usr/sbin/sysctl")
        .args(["-n", "hw.perflevel0.physicalcpu"])
        .output()
        && let Ok(cores) = String::from_utf8_lossy(&output.stdout)
            .trim()
            .parse::<u32>()
    {
        return requested.min(cores.max(1));
    }
    requested
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quick::test_common::tempdir;

    #[test]
    fn the_human_index_keeps_the_x_models_even_when_y_has_different_ids() {
        let temp = tempdir().unwrap();
        let root = temp.path();
        let genome = root.join("genome.fa");
        let input = root.join("input.gtf");
        let sequence = "ATGC".repeat(6500);
        std::fs::write(&genome, format!(">chrX\n{sequence}\n>chrY\n{sequence}\n")).unwrap();
        assert!(duplicate_y_par("chrY", "56887901", "56887904"));
        let mut rows = String::new();
        for (chromosome, gene, start) in [
            ("chrX", "CopyX", 25_000),
            ("chrY", "CopyY", 25_000),
            ("chrY", "Outside", 5000),
            ("patch", "Missing", 500),
        ] {
            for feature in ["gene", "transcript", "exon"] {
                let end = start + 3;
                let attrs = format!(
                    "gene_id \"{gene}\"; gene_name \"{gene}\"; gene_type \"protein_coding\"; transcript_id \"T{gene}\"; transcript_type \"protein_coding\";"
                );
                rows.push_str(&format!(
                    "{chromosome}\tfixture\t{feature}\t{start}\t{end}\t.\t+\t.\t{attrs}\n"
                ));
            }
        }
        std::fs::write(&input, rows).unwrap();
        let names = root.join("names.tsv");
        filter(
            Selection::HumanGencode,
            &genome,
            &input,
            &root.join("out.gtf.gz"),
            &names,
            &|| Ok(()),
        )
        .unwrap();
        let selected = std::fs::read_to_string(names).unwrap();
        assert_eq!(selected, "CopyX\tCopyX\nOutside\tOutside\n");
    }

    #[test]
    fn ensembl_and_custom_annotations_use_the_types_they_provide() {
        let tmp = tempdir().unwrap();
        let genome = tmp.path().join("genome.fa");
        let gtf = tmp.path().join("genes.gtf");
        std::fs::write(&genome, format!(">7\n{}\n", "ACGT".repeat(300))).unwrap();
        let rows = [
            ("7", "gene", r#"gene_id "long"; gene_name "named"; gene_biotype "lincRNA";"#),
            ("7", "exon", r#"gene_id "long"; transcript_id "long1";"#),
            ("7", "exon", r#"gene_id "receptor"; transcript_id "receptor1"; gene_biotype "IG_V_pseudogene"; transcript_biotype "IG_V_pseudogene";"#),
            ("7", "exon", r#"gene_id "pseudogene"; transcript_id "pseudo1"; gene_type "processed_pseudogene";"#),
            ("7", "exon", r#"gene_id "small"; transcript_id "small1"; gene_biotype "miRNA";"#),
            ("7", "transcript", r#"gene_id "joined"; transcript_id "joined1"; gene_biotype "protein_coding"; tag "readthrough_transcript";"#),
            ("7", "exon", r#"gene_id "joined"; transcript_id "joined1";"#),
            ("7", "exon", r#"gene_id "untyped"; transcript_id "untyped1";"#),
            ("patch", "exon", r#"gene_id "outside"; transcript_id "outside1";"#),
        ].into_iter().map(|(seq, feature, attrs)| format!("{seq}\tfixture\t{feature}\t1\t100\t.\t+\t.\t{attrs}\n")).collect::<String>();
        std::fs::write(&gtf, rows).unwrap();
        let selected = choose(Selection::Ensembl, &genome, &gtf, &|| Ok(())).unwrap();
        assert_eq!(selected.symbols.len(), 2);
        assert_eq!(selected.symbols["long"], "named");
        assert_eq!(selected.symbols["receptor"], "receptor");
        let selected = choose(Selection::Files, &genome, &gtf, &|| Ok(())).unwrap();
        assert_eq!(
            selected.transcripts,
            HashSet::from(["long1".into(), "receptor1".into(), "untyped1".into()])
        );
    }
}
