//! Prepare the GENCODE annotation for a gene-expression index.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufRead, BufWriter, Write};
use std::path::Path;

use anyhow::{Context, Result, ensure};
use flate2::{Compression, write::GzEncoder};
use sandhill_proto::ReadsOrganism;

use super::annotation::{attribute, text};

fn gene_type_kept(kind: &str) -> bool {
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

pub(super) fn filter(
    organism: ReadsOrganism,
    genome: &Path,
    gtf: &Path,
    filtered: &Path,
    symbols: &Path,
    check: &dyn Fn() -> Result<()>,
) -> Result<(usize, usize)> {
    let mut contigs = HashSet::new();
    let mut fasta = text(genome)?;
    let mut row = String::new();
    let mut line = 0;
    while fasta.read_line(&mut row)? != 0 {
        if line % 8192 == 0 {
            check()?;
        }
        if let Some(name) = row
            .strip_prefix('>')
            .and_then(|s| s.split_whitespace().next())
        {
            contigs.insert(name.to_owned());
        }
        row.clear();
        line += 1;
    }

    let mut genes = HashMap::new();
    let mut eligible = HashSet::new();
    let mut readthrough = HashSet::new();
    visit(gtf, check, |_row, fields| {
        let Some([contig, _, kind, start, end, _, _, _, attrs]) = fields else {
            return Ok(());
        };
        if !contigs.contains(contig) {
            return Ok(());
        }
        match kind {
            "gene" => {
                if organism == ReadsOrganism::Human && duplicate_y_par(contig, start, end) {
                    return Ok(());
                }
                let gene = attribute(attrs, "gene_id").context("A GTF gene has no ID.")?;
                let symbol = attribute(attrs, "gene_name").unwrap_or(gene);
                genes.insert(gene.to_owned(), symbol.to_owned());
            }
            "transcript" => {
                if attrs.split(';').any(|attr| {
                    let attr = attr.trim();
                    attr == "tag \"readthrough_transcript\""
                        || (organism == ReadsOrganism::Human
                            && contig == "chrY"
                            && attr == "tag \"PAR\"")
                }) {
                    let id =
                        attribute(attrs, "transcript_id").context("A GTF transcript has no ID.")?;
                    readthrough.insert(id.to_owned());
                } else if ["gene_type", "transcript_type"]
                    .into_iter()
                    .all(|key| attribute(attrs, key).is_some_and(gene_type_kept))
                {
                    let gene =
                        attribute(attrs, "gene_id").context("A GTF transcript has no gene ID.")?;
                    eligible.insert(gene.to_owned());
                }
            }
            _ => {}
        }
        Ok(())
    })?;
    let on_assembly = genes.len();
    genes.retain(|gene, _| eligible.contains(gene));
    ensure!(
        !genes.is_empty(),
        "No genes in the annotation qualify for the single-cell index."
    );

    let mut selected = GzEncoder::new(BufWriter::new(File::create(filtered)?), Compression::fast());
    visit(gtf, check, |row, fields| {
        if let Some([contig, _, _, _, _, _, _, _, attrs]) = fields
            && (!contigs.contains(contig)
                || attribute(attrs, "gene_id").is_none_or(|id| !genes.contains_key(id))
                || attribute(attrs, "transcript_id").is_some_and(|id| readthrough.contains(id)))
        {
            return Ok(());
        }
        writeln!(selected, "{row}")?;
        Ok(())
    })?;
    selected.finish()?.flush()?;

    let mut names = BufWriter::new(File::create(symbols)?);
    let mut ordered: Vec<_> = genes.iter().collect();
    ordered.sort_unstable();
    for (id, name) in ordered {
        writeln!(names, "{id}\t{name}")?;
    }
    names.flush()?;
    Ok((genes.len(), on_assembly))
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
    println!("Selecting genes from the GENCODE annotation.");
    let (kept, on_assembly) = filter(
        reference.reference.organism,
        genome,
        &inputs.annotation,
        &selected,
        &symbols,
        check,
    )?;
    println!("Kept {kept} of {on_assembly} genes on the primary assembly.");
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
        "Building the single-cell index with {threads} threads and a {sort_memory} GiB sort limit."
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
        std::fs::write(&genome, ">chrX\nATGC\n>chrY\nATGC\n").unwrap();
        let mut rows = String::new();
        for (chromosome, gene, start) in [
            ("chrX", "CopyX", 25_000),
            ("chrY", "CopyY", 25_000),
            ("chrY", "CopyY2", 56_887_901),
            ("chrY", "Outside", 10_000_001),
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
            ReadsOrganism::Human,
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
}
