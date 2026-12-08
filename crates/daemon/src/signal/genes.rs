//! The Signal tab's gene file: every gene of the run's own annotation
//! with one transcript to draw, made once in one pass over the GTF
//! (`docs/design/done/genome-browser-plan.md`, section 4).
//!
//! The transcript drawn is the one GENCODE tags `MANE_Select`, else
//! `Ensembl_canonical`, else the longest (most exon bases; the first id on
//! a tie). The file is tab-separated text, a line a gene, sorted by
//! chromosome and start, places 0-based with the end excluded. Its first
//! line is [`HEADER`]; then each gene's chromosome, start, end, strand,
//! id, name, kind, transcript, exon starts, exon lengths, coding start
//! and coding end. Exon starts are from the gene's start and lengths
//! their lengths, comma-separated; the coding part is `.` `.` for a
//! transcript that codes for nothing.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;

use anyhow::{Context, Result, bail, ensure};

/// The gene file's first line.
pub const HEADER: &str = "#sandhill-genes\t1";
/// The gene file's name in its folder.
pub const FILE: &str = "genes.tsv";

/// A gene and the transcript drawn for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gene {
    pub chromosome: String,
    pub start: u32,
    pub end: u32,
    /// `+`, `-` or `.`.
    pub strand: char,
    pub id: String,
    pub name: String,
    /// GENCODE's `gene_type`: `protein_coding`, `lncRNA`…
    pub kind: String,
    pub transcript: String,
    /// The transcript's exons, in order along the genome.
    pub exons: Vec<(u32, u32)>,
    /// The coding part, start and stop codons included.
    pub coding: Option<(u32, u32)>,
}

/// What [`make`] wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Made {
    pub genes: usize,
    pub bytes: u64,
}

/// Makes the gene file `out` from the annotation `gtf` (plain or
/// gzipped), written whole or not at all.
pub fn make(gtf: &Path, out: &Path) -> Result<Made> {
    let file = File::open(gtf).with_context(|| format!("Could not open {}.", gtf.display()))?;
    let mut head = [0u8; 2];
    let gzipped = File::open(gtf)?.read_exact(&mut head).is_ok() && head == [0x1f, 0x8b];
    let reader: Box<dyn Read> = if gzipped {
        Box::new(flate2::read::MultiGzDecoder::new(file))
    } else {
        Box::new(file)
    };
    let genes = from_gtf(BufReader::with_capacity(1 << 20, reader))
        .with_context(|| format!("Could not read the annotation {}.", gtf.display()))?;
    let text = write(&genes);
    crate::files::write_atomic(out, text.as_bytes())?;
    Ok(Made {
        genes: genes.len(),
        bytes: text.len() as u64,
    })
}

#[derive(Default)]
struct Transcript {
    gene: String,
    tagged: u8,
    exons: Vec<(u32, u32)>,
    coding: Option<(u32, u32)>,
}

/// The genes of a GTF, each with its transcript to draw, sorted.
pub fn from_gtf(input: impl BufRead) -> Result<Vec<Gene>> {
    let mut genes: Vec<Gene> = Vec::new();
    let mut gene_at: HashMap<String, usize> = HashMap::new();
    let mut transcripts: HashMap<String, Transcript> = HashMap::new();
    for (number, line) in input.lines().enumerate() {
        let line = line?;
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.splitn(9, '\t').collect();
        let [chromosome, _, feature, start, end, _, strand, _, attributes] = fields[..] else {
            bail!("Line {} has {} fields, not 9.", number + 1, fields.len());
        };
        if !matches!(
            feature,
            "gene" | "transcript" | "exon" | "CDS" | "start_codon" | "stop_codon"
        ) {
            continue;
        }
        let place = || -> Result<(u32, u32)> {
            let start: u32 = start.parse().ok().filter(|&s| s > 0).with_context(|| {
                format!("Line {} starts at {start:?}, not a place.", number + 1)
            })?;
            let end: u32 = end.parse().ok().filter(|&e| e >= start).with_context(|| {
                format!("Line {} ends at {end:?}, before it starts.", number + 1)
            })?;
            // 1-based with the end included, to 0-based with it excluded.
            Ok((start - 1, end))
        };
        let attributes = attributes_of(attributes);
        let attribute = |key: &str| {
            attributes
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| v.as_str())
        };
        let (start, end) = place()?;
        if feature == "gene" {
            let id = attribute("gene_id")
                .with_context(|| format!("Line {} has no gene_id.", number + 1))?;
            gene_at.insert(id.to_owned(), genes.len());
            genes.push(Gene {
                chromosome: chromosome.to_owned(),
                start,
                end,
                strand: strand
                    .chars()
                    .next()
                    .filter(|c| "+-".contains(*c))
                    .unwrap_or('.'),
                id: id.to_owned(),
                name: attribute("gene_name").unwrap_or(id).to_owned(),
                kind: attribute("gene_type").unwrap_or_default().to_owned(),
                transcript: String::new(),
                exons: Vec::new(),
                coding: None,
            });
            continue;
        }
        let Some(id) = attribute("transcript_id") else {
            continue;
        };
        let transcript = transcripts.entry(id.to_owned()).or_default();
        match feature {
            "transcript" => {
                transcript.gene = attribute("gene_id").unwrap_or_default().to_owned();
                let tags = attributes.iter().filter(|(k, _)| *k == "tag");
                for (_, tag) in tags {
                    transcript.tagged = transcript.tagged.max(match tag.as_str() {
                        "MANE_Select" => 2,
                        "Ensembl_canonical" => 1,
                        _ => 0,
                    });
                }
            }
            "exon" => transcript.exons.push((start, end)),
            _ => {
                transcript.coding = Some(match transcript.coding {
                    Some((from, to)) => (from.min(start), to.max(end)),
                    None => (start, end),
                })
            }
        }
    }
    let mut picked: Vec<Option<(String, Transcript)>> = (0..genes.len()).map(|_| None).collect();
    for (id, mut transcript) in transcripts {
        let Some(&at) = gene_at.get(&transcript.gene) else {
            continue;
        };
        if transcript.exons.is_empty() {
            continue;
        }
        transcript.exons.sort_unstable();
        let better = match &picked[at] {
            None => true,
            Some((best_id, best)) => {
                let length =
                    |t: &Transcript| t.exons.iter().map(|(s, e)| u64::from(e - s)).sum::<u64>();
                (
                    transcript.tagged,
                    length(&transcript),
                    std::cmp::Reverse(&id),
                ) > (best.tagged, length(best), std::cmp::Reverse(best_id))
            }
        };
        if better {
            picked[at] = Some((id, transcript));
        }
    }
    for (gene, picked) in genes.iter_mut().zip(picked) {
        if let Some((id, transcript)) = picked {
            gene.transcript = id;
            // Exons outside the gene (never in GENCODE) are left out
            // rather than drawn beyond it.
            gene.exons = transcript
                .exons
                .into_iter()
                .filter(|&(s, e)| s >= gene.start && e <= gene.end)
                .collect();
            gene.coding = transcript
                .coding
                .map(|(s, e)| (s.max(gene.start), e.min(gene.end)))
                .filter(|(s, e)| s < e);
        }
    }
    sort(&mut genes);
    Ok(genes)
}

fn sort(genes: &mut [Gene]) {
    genes.sort_by(|a, b| {
        (&a.chromosome, a.start, a.end, &a.id).cmp(&(&b.chromosome, b.start, b.end, &b.id))
    });
}

/// A GTF line's attributes, `key "value"; key value;`, in order; a key
/// such as `tag` can come more than once.
pub fn attributes_of(text: &str) -> Vec<(&str, String)> {
    let mut found = Vec::new();
    let mut rest = text.trim_start();
    while !rest.is_empty() {
        let key_end = rest
            .find(|c: char| c.is_whitespace() || c == ';')
            .unwrap_or(rest.len());
        let key = &rest[..key_end];
        rest = rest[key_end..].trim_start_matches([' ', '\t']);
        let value;
        if let Some(quoted) = rest.strip_prefix('"') {
            let close = quoted.find('"').unwrap_or(quoted.len());
            value = quoted[..close].to_owned();
            rest = quoted.get(close + 1..).unwrap_or("");
        } else {
            let value_end = rest.find(';').unwrap_or(rest.len());
            value = rest[..value_end].trim_end().to_owned();
            rest = &rest[value_end..];
        }
        if !key.is_empty() {
            found.push((key, value));
        }
        rest = rest.trim_start_matches([' ', '\t']);
        rest = rest.strip_prefix(';').unwrap_or(rest).trim_start();
    }
    found
}

/// The gene file's text.
pub fn write(genes: &[Gene]) -> String {
    let mut text = String::with_capacity(genes.len() * 160);
    text.push_str(HEADER);
    text.push('\n');
    for gene in genes {
        let starts: Vec<String> = gene
            .exons
            .iter()
            .map(|(s, _)| (s - gene.start).to_string())
            .collect();
        let lengths: Vec<String> = gene
            .exons
            .iter()
            .map(|(s, e)| (e - s).to_string())
            .collect();
        let (coding_start, coding_end) = match gene.coding {
            Some((s, e)) => (s.to_string(), e.to_string()),
            None => (".".into(), ".".into()),
        };
        let _ = writeln!(
            text,
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            gene.chromosome,
            gene.start,
            gene.end,
            gene.strand,
            gene.id,
            gene.name,
            gene.kind,
            gene.transcript,
            starts.join(","),
            lengths.join(","),
            coding_start,
            coding_end,
        );
    }
    text
}

/// Reads a gene file back.
pub fn read(text: &str) -> Result<Vec<Gene>> {
    let mut lines = text.lines();
    ensure!(
        lines.next() == Some(HEADER),
        "This isn't a gene file Sandhill made, or it's from a newer Sandhill."
    );
    let mut genes = Vec::new();
    for (number, line) in lines.enumerate() {
        let gene =
            parse_line(line).with_context(|| format!("Line {} of the gene file", number + 2))?;
        genes.push(gene);
    }
    Ok(genes)
}

fn parse_line(line: &str) -> Result<Gene> {
    let fields: Vec<&str> = line.split('\t').collect();
    let [
        chromosome,
        start,
        end,
        strand,
        id,
        name,
        kind,
        transcript,
        starts,
        lengths,
        coding_start,
        coding_end,
    ] = fields[..]
    else {
        bail!("has {} fields, not 12.", fields.len());
    };
    let start: u32 = start.parse().context("the start isn't a number")?;
    let end: u32 = end.parse().context("the end isn't a number")?;
    ensure!(start < end, "the gene ends before it starts");
    let mut strand_chars = strand.chars();
    let strand = match (strand_chars.next(), strand_chars.next()) {
        (Some(c @ ('+' | '-' | '.')), None) => c,
        _ => bail!("the strand {strand:?} isn't +, - or ."),
    };
    let numbers = |list: &str| -> Result<Vec<u32>> {
        if list.is_empty() {
            return Ok(Vec::new());
        }
        list.split(',')
            .map(|n| n.parse::<u32>().context("an exon isn't a number"))
            .collect()
    };
    let (starts, lengths) = (numbers(starts)?, numbers(lengths)?);
    ensure!(
        starts.len() == lengths.len(),
        "exon starts and lengths differ in number"
    );
    let mut exons = Vec::with_capacity(starts.len());
    for (offset, length) in starts.into_iter().zip(lengths) {
        let exon_start = start
            .checked_add(offset)
            .context("an exon is past the genome")?;
        let exon_end = exon_start
            .checked_add(length)
            .context("an exon is past the genome")?;
        ensure!(
            length > 0 && exon_end <= end,
            "an exon lies outside the gene"
        );
        exons.push((exon_start, exon_end));
    }
    let coding = match (coding_start, coding_end) {
        (".", ".") => None,
        (s, e) => {
            let (s, e): (u32, u32) = (s.parse()?, e.parse()?);
            ensure!(
                s < e && s >= start && e <= end,
                "the coding part lies outside the gene"
            );
            Some((s, e))
        }
    };
    Ok(Gene {
        chromosome: chromosome.to_owned(),
        start,
        end,
        strand,
        id: id.to_owned(),
        name: name.to_owned(),
        kind: kind.to_owned(),
        transcript: transcript.to_owned(),
        exons,
        coding,
    })
}

/// The genes named `name`, in any case: a name can belong to more than
/// one gene.
pub fn named<'a>(genes: &'a [Gene], name: &str) -> Vec<&'a Gene> {
    genes
        .iter()
        .filter(|gene| gene.name.eq_ignore_ascii_case(name))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    const SMALL: &str = "\
##format: gtf
chr19\tHAVANA\tgene\t1001\t2000\t.\t+\t.\tgene_id \"G1.1\"; gene_type \"protein_coding\"; gene_name \"ONE\"; level 2;
chr19\tHAVANA\ttranscript\t1001\t2000\t.\t+\t.\tgene_id \"G1.1\"; transcript_id \"T1.1\"; tag \"basic\"; tag \"Ensembl_canonical\";
chr19\tHAVANA\texon\t1001\t1100\t.\t+\t.\tgene_id \"G1.1\"; transcript_id \"T1.1\"; exon_number 1;
chr19\tHAVANA\texon\t1901\t2000\t.\t+\t.\tgene_id \"G1.1\"; transcript_id \"T1.1\"; exon_number 2;
chr19\tHAVANA\ttranscript\t1001\t2000\t.\t+\t.\tgene_id \"G1.1\"; transcript_id \"T2.1\"; tag \"basic\"; tag \"MANE_Select\"; tag \"Ensembl_canonical\";
chr19\tHAVANA\texon\t1001\t1050\t.\t+\t.\tgene_id \"G1.1\"; transcript_id \"T2.1\";
chr19\tHAVANA\tCDS\t1021\t1050\t.\t+\t0\tgene_id \"G1.1\"; transcript_id \"T2.1\";
chr19\tHAVANA\texon\t1951\t2000\t.\t+\t.\tgene_id \"G1.1\"; transcript_id \"T2.1\";
chr19\tHAVANA\tCDS\t1951\t1960\t.\t+\t0\tgene_id \"G1.1\"; transcript_id \"T2.1\";
chr19\tHAVANA\tstop_codon\t1961\t1963\t.\t+\t0\tgene_id \"G1.1\"; transcript_id \"T2.1\";
chr1\tHAVANA\tgene\t11\t500\t.\t-\t.\tgene_id \"G2.1\"; gene_type \"lncRNA\"; gene_name \"TWO\";
chr1\tHAVANA\ttranscript\t11\t300\t.\t-\t.\tgene_id \"G2.1\"; transcript_id \"T3.1\";
chr1\tHAVANA\texon\t11\t300\t.\t-\t.\tgene_id \"G2.1\"; transcript_id \"T3.1\";
chr1\tHAVANA\ttranscript\t100\t500\t.\t-\t.\tgene_id \"G2.1\"; transcript_id \"T4.1\";
chr1\tHAVANA\texon\t100\t200\t.\t-\t.\tgene_id \"G2.1\"; transcript_id \"T4.1\";
chr1\tHAVANA\texon\t301\t500\t.\t-\t.\tgene_id \"G2.1\"; transcript_id \"T4.1\";
chr1\tHAVANA\tUTR\t301\t500\t.\t-\t.\tgene_id \"G2.1\"; transcript_id \"T4.1\";
";

    #[test]
    fn mane_select_then_canonical_then_the_longest() {
        let genes = from_gtf(SMALL.as_bytes()).unwrap();
        assert_eq!(genes.len(), 2);
        // chr1 sorts before chr19.
        let two = &genes[0];
        assert_eq!(
            (two.name.as_str(), two.kind.as_str(), two.strand),
            ("TWO", "lncRNA", '-')
        );
        assert_eq!((two.start, two.end), (10, 500));
        // Neither is tagged: T3 has 290 exon bases, T4 301.
        assert_eq!(two.transcript, "T4.1");
        assert_eq!(two.exons, vec![(99, 200), (300, 500)]);
        assert_eq!(two.coding, None);
        let one = &genes[1];
        assert_eq!(one.transcript, "T2.1");
        assert_eq!(one.exons, vec![(1000, 1050), (1950, 2000)]);
        // The coding part runs to the end of the stop codon.
        assert_eq!(one.coding, Some((1020, 1963)));
        assert_eq!(read(&write(&genes)).unwrap(), genes);
        assert_eq!(named(&genes, "one").len(), 1);
    }

    #[test]
    fn attributes_keep_repeated_tags_and_bare_numbers() {
        let found = attributes_of(
            "gene_id \"ENSG1.2\"; level 2; tag \"basic\"; tag \"MANE_Select\"; exon_number 3;",
        );
        assert_eq!(
            found,
            vec![
                ("gene_id", "ENSG1.2".to_owned()),
                ("level", "2".to_owned()),
                ("tag", "basic".to_owned()),
                ("tag", "MANE_Select".to_owned()),
                ("exon_number", "3".to_owned()),
            ]
        );
    }

    #[test]
    fn a_damaged_gene_file_says_which_line() {
        let mut text = write(&from_gtf(SMALL.as_bytes()).unwrap());
        text.push_str("chr2\t10\t5\t+\tG\tN\tk\tT\t\t\t.\t.\n");
        let error = format!("{:#}", read(&text).unwrap_err());
        assert!(
            error.contains("Line 4") && error.contains("ends before"),
            "{error}"
        );
        assert!(read("chr1\t1\t2\n").is_err());
    }

    fn word() -> impl Strategy<Value = String> {
        "[A-Za-z0-9_.:-]{1,12}"
    }

    fn gene() -> impl Strategy<Value = Gene> {
        (
            word(),
            0u32..1_000_000,
            1u32..50_000,
            prop_oneof![Just('+'), Just('-'), Just('.')],
            (word(), word(), word(), word()),
            proptest::collection::vec((0u32..200, 1u32..300), 0..12),
            any::<bool>(),
        )
            .prop_map(
                |(
                    chromosome,
                    start,
                    length,
                    strand,
                    (id, name, kind, transcript),
                    steps,
                    coding,
                )| {
                    let mut at = start;
                    let mut exons = Vec::new();
                    for (gap, exon) in steps {
                        let s = at + gap;
                        let e = s + exon;
                        exons.push((s, e));
                        at = e;
                    }
                    let end = at.max(start + length);
                    let coding = (coding && !exons.is_empty())
                        .then(|| (exons[0].0, exons[exons.len() - 1].1));
                    Gene {
                        chromosome,
                        start,
                        end,
                        strand,
                        id,
                        name,
                        kind,
                        transcript,
                        exons,
                        coding,
                    }
                },
            )
    }

    proptest! {
        /// A gene file read back equals what was written.
        #[test]
        fn a_gene_file_reads_back_as_written(mut genes in proptest::collection::vec(gene(), 0..30)) {
            sort(&mut genes);
            prop_assert_eq!(read(&write(&genes)).unwrap(), genes);
        }

        /// Attributes written as GTF writes them read back in order.
        #[test]
        fn gtf_attributes_read_back(pairs in proptest::collection::vec(("[a-z_]{1,10}", "[A-Za-z0-9_. :-]{0,20}", any::<bool>()), 0..12)) {
            let mut text = String::new();
            for (key, value, quoted) in &pairs {
                // A bare value is a single word, as GTF's numbers are.
                if *quoted || value.is_empty() || value.contains(' ') {
                    text.push_str(&format!("{key} \"{value}\"; "));
                } else {
                    text.push_str(&format!("{key} {value}; "));
                }
            }
            let found = attributes_of(&text);
            let expected: Vec<(&str, String)> = pairs
                .iter()
                .map(|(k, v, _)| (k.as_str(), v.clone()))
                .collect();
            prop_assert_eq!(found, expected);
        }
    }
}
