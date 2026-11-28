//! Check FASTA against a GTF, and prepare transcript FASTA and a matching
//! transcript-to-gene annotation. Genome inputs are read one contig at a time.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::File;
use std::io::{BufRead, BufReader, BufWriter, Read, Seek, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};
use flate2::read::MultiGzDecoder;

pub(super) struct Inputs {
    pub annotation: PathBuf,
    pub genome: Option<PathBuf>,
    pub transcripts: Vec<PathBuf>,
}

pub(super) struct Counts {
    pub transcripts: usize,
    pub genes: usize,
}

pub(super) fn gzip(file: &mut File) -> std::io::Result<bool> {
    let mut magic = [0; 2];
    let got = file.read(&mut magic)?;
    file.rewind()?;
    Ok(got == magic.len() && magic == [0x1f, 0x8b])
}

pub(super) fn text(path: &Path) -> Result<impl BufRead> {
    let mut file =
        File::open(path).with_context(|| format!("Couldn't open {}.", path.display()))?;
    let input: Box<dyn Read> = if gzip(&mut file)? {
        Box::new(MultiGzDecoder::new(file))
    } else {
        Box::new(file)
    };
    Ok(BufReader::with_capacity(128 * 1024, input))
}

#[derive(Default)]
struct Gene {
    name: Option<String>,
    kind: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Strand(char);

struct Transcript {
    gene: String,
    contig: String,
    strand: Strand,
    span: Range<usize>,
    version: Option<String>,
    exons: Vec<Range<usize>>,
}

#[derive(Default)]
struct Annotation {
    genes: HashMap<String, Gene>,
    transcripts: BTreeMap<String, Transcript>,
}

pub(super) fn attribute<'a>(field: &'a str, key: &str) -> Option<&'a str> {
    field.split(';').find_map(|attr| {
        let (name, value) = attr.trim().split_once(char::is_whitespace)?;
        if name != key {
            return None;
        }
        let value = value.trim().strip_prefix('"')?.strip_suffix('"')?;
        (!value.is_empty() && !value.contains(['"', '\t', '\r', '\n'])).then_some(value)
    })
}

fn coordinates(start: &str, end: &str) -> Option<Range<usize>> {
    let start = start.parse::<usize>().ok()?.checked_sub(1)?;
    let end = end.parse::<usize>().ok()?;
    (start < end).then_some(start..end)
}

impl Annotation {
    fn load(path: &Path, check: &dyn Fn() -> Result<()>) -> Result<Self> {
        let mut annotation = Self::default();
        let input = text(path)?;
        for (i, row) in input.lines().enumerate() {
            if i % 2048 == 0 {
                check()?;
            }
            let row = row.with_context(|| format!("Couldn't read the GTF near line {}.", i + 1))?;
            if row.trim().is_empty() || row.starts_with('#') {
                continue;
            }
            let fields: Vec<_> = row.split('\t').collect();
            let [contig, _, feature, start, end, _, strand, _, attr] = fields.as_slice() else {
                bail!(
                    "The annotation needs nine tab-separated GTF columns. Check line {}.",
                    i + 1
                );
            };
            if !matches!(*feature, "gene" | "transcript" | "exon") {
                continue;
            }
            let gene = attribute(attr, "gene_id")
                .with_context(|| format!("GTF line {} is missing gene_id.", i + 1))?;
            let metadata = annotation.genes.entry(gene.to_owned()).or_default();
            if let Some(symbol) = attribute(attr, "gene_name") {
                metadata.name.get_or_insert_with(|| symbol.to_owned());
            }
            if let Some(kind) =
                attribute(attr, "gene_type").or_else(|| attribute(attr, "gene_biotype"))
            {
                metadata.kind.get_or_insert_with(|| kind.to_owned());
            }
            if *feature == "gene" {
                continue;
            }
            let id = attribute(attr, "transcript_id").with_context(|| {
                format!(
                    "GTF line {} is missing transcript_id. Choose a GTF with transcript names.",
                    i + 1
                )
            })?;
            ensure!(
                !id.contains(['|', ' ']),
                "Transcript {id} needs a single FASTA identifier without a bar or spaces."
            );
            let span = coordinates(start, end).with_context(|| {
                format!(
                    "Transcript {id} has invalid coordinates on GTF line {}.",
                    i + 1
                )
            })?;
            let strand = match *strand {
                "+" => Strand('+'),
                "-" => Strand('-'),
                _ => bail!(
                    "Transcript {id} needs a + or - strand on GTF line {}.",
                    i + 1
                ),
            };
            let version = attribute(attr, "transcript_version");
            let t = annotation
                .transcripts
                .entry(id.into())
                .or_insert_with(|| Transcript {
                    gene: gene.to_owned(),
                    contig: (*contig).into(),
                    strand,
                    span: span.clone(),
                    version: version.map(str::to_owned),
                    exons: Vec::new(),
                });
            ensure!(
                t.gene == gene && t.contig == *contig && t.strand == strand,
                "Transcript {id} has different genes, sequences or strands in the annotation."
            );
            if let Some(version) = version {
                let previous = t.version.get_or_insert_with(|| version.into());
                ensure!(
                    previous == version,
                    "Transcript {id} has different versions in the annotation."
                );
            }
            t.span.start = t.span.start.min(span.start);
            t.span.end = t.span.end.max(span.end);
            if *feature == "exon" {
                t.exons.push(span);
            }
        }
        ensure!(
            !annotation.transcripts.is_empty(),
            "The annotation has no GTF transcripts or exons with transcript and gene identifiers."
        );
        Ok(annotation)
    }

    fn transcript(&self, id: &str) -> Result<(&str, &Transcript)> {
        if let Some((key, transcript)) = self.transcripts.get_key_value(id) {
            return Ok((key, transcript));
        }
        if let Some((base, version)) = id.rsplit_once('.')
            && !version.is_empty()
            && version.bytes().all(|b| b.is_ascii_digit())
            && let Some((key, transcript)) = self.transcripts.get_key_value(base)
        {
            if let Some(want) = &transcript.version {
                ensure!(
                    want == version,
                    "Transcript {id} has a different version in the annotation ({base}.{want})."
                );
            }
            return Ok((key, transcript));
        }
        bail!(
            "Transcript {id} is in the FASTA but missing from the GTF. Choose transcript sequences and an annotation from the same release."
        )
    }
}

fn base(byte: u8) -> Option<u8> {
    match byte.to_ascii_uppercase() {
        b'U' => Some(b'T'),
        b @ (b'A' | b'C' | b'G' | b'T' | b'N' | b'R' | b'Y' | b'S' | b'W' | b'K' | b'M' | b'B'
        | b'D' | b'H' | b'V') => Some(b),
        _ => None,
    }
}

fn complement(base: u8) -> u8 {
    match base {
        b'A' => b'T',
        b'T' => b'A',
        b'C' => b'G',
        b'G' => b'C',
        b'R' => b'Y',
        b'Y' => b'R',
        b'K' => b'M',
        b'M' => b'K',
        b'B' => b'V',
        b'V' => b'B',
        b'D' => b'H',
        b'H' => b'D',
        b => b,
    }
}

pub(super) fn fasta(
    path: &Path,
    keep_bases: bool,
    check: &dyn Fn() -> Result<()>,
    mut visit: impl FnMut(&str, usize, &[u8]) -> Result<()>,
) -> Result<()> {
    let mut input = text(path)?;
    let mut line = Vec::new();
    let mut found = HashSet::new();
    let mut length = 0;
    let mut id: Option<String> = None;
    let mut seq = Vec::new();
    let file = path
        .file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy();
    for row_number in 0_u64.. {
        if row_number % 2048 == 0 {
            check()?;
        }
        line.clear();
        let n = input
            .read_until(b'\n', &mut line)
            .with_context(|| format!("Couldn't read {file}. A compressed FASTA may be damaged."))?;
        if n == 0 {
            break;
        }
        let row = line.trim_ascii();
        if let Some(header) = row.strip_prefix(b">") {
            check()?;
            if let Some(old) = id.take() {
                ensure!(
                    length > 0,
                    "{file} has an empty FASTA sequence named {old}."
                );
                visit(&old, length, &seq)?;
            }
            let name = header
                .split(u8::is_ascii_whitespace)
                .next()
                .and_then(|v| std::str::from_utf8(v).ok())
                .filter(|name| !name.is_empty())
                .with_context(|| format!("{file} has a FASTA record without a name."))?;
            ensure!(
                found.insert(name.to_owned()),
                "{file} has more than one FASTA sequence named {name}."
            );
            id = Some(name.to_owned());
            seq.clear();
            length = 0;
        } else if !row.is_empty() {
            let id = id
                .as_ref()
                .with_context(|| format!("{file} doesn't start with a FASTA sequence name."))?;
            length += row.len();
            for &byte in row {
                let n = base(byte).with_context(|| {
                    format!("{file} has a letter other than a DNA base in {id}.")
                })?;
                if keep_bases {
                    seq.push(n);
                }
            }
        }
    }
    let id = id.with_context(|| format!("{file} has no FASTA sequences."))?;
    ensure!(length > 0, "{file} has an empty FASTA sequence named {id}.");
    visit(&id, length, &seq)
}

struct Outputs {
    fasta: BufWriter<File>,
    annotation: BufWriter<File>,
}

impl Outputs {
    fn write(&mut self, id: &str, tx: &Transcript, gene: &Gene, sequence: &[u8]) -> Result<()> {
        writeln!(self.fasta, ">{id}")?;
        for line in sequence.chunks(80) {
            self.fasta.write_all(line)?;
            self.fasta.write_all(b"\n")?;
        }
        writeln!(
            self.annotation,
            "{}\tSandhill\ttranscript\t{}\t{}\t.\t{}\t.\tgene_id \"{}\"; transcript_id \"{id}\"; gene_name \"{}\"; gene_type \"{}\";",
            tx.contig,
            tx.span.start + 1,
            tx.span.end,
            tx.strand.0,
            tx.gene,
            gene.name.as_deref().unwrap_or(&tx.gene),
            gene.kind.as_deref().unwrap_or(""),
        )?;
        Ok(())
    }
}

fn emit(
    ids: &mut HashSet<String>,
    used_genes: &mut HashSet<String>,
    output: &mut Option<Outputs>,
    annotation: &Annotation,
    id: &str,
    tx: &Transcript,
    sequence: &[u8],
) -> Result<()> {
    // Salmon builds a 31-base index. Shorter annotated sequences cannot
    // contribute counts and are left out of both the index and its map.
    if sequence.len() < 31 {
        return Ok(());
    }
    ensure!(
        ids.insert(id.into()),
        "More than one input sequence uses transcript name {id}."
    );
    used_genes.insert(tx.gene.clone());
    if let Some(out) = output {
        out.write(id, tx, &annotation.genes[&tx.gene], sequence)?;
    }
    Ok(())
}

pub(super) const ANNOTATION: &str = "transcript-annotation.gtf";
pub(super) const TRANSCRIPTS: &str = "transcripts.fa";

pub(super) fn prepare(
    inputs: &Inputs,
    folder: Option<&Path>,
    check: &dyn Fn() -> Result<()>,
) -> Result<Counts> {
    let mut annotation = Annotation::load(&inputs.annotation, check)?;
    let mut output = folder
        .map(|folder| -> Result<_> {
            Ok(Outputs {
                fasta: BufWriter::new(File::create(folder.join(TRANSCRIPTS))?),
                annotation: BufWriter::new(File::create(folder.join(ANNOTATION))?),
            })
        })
        .transpose()?;
    let (mut ids, mut used_genes) = (HashSet::new(), HashSet::new());
    let mut by_contig = BTreeMap::<String, Vec<String>>::new();
    if let Some(genome) = &inputs.genome {
        for (id, tx) in &mut annotation.transcripts {
            if inputs.transcripts.is_empty() {
                ensure!(
                    !tx.exons.is_empty(),
                    "Transcript {id} has no exons in the GTF. Choose an annotation with exon coordinates, or give Sandhill a transcript FASTA."
                );
                tx.exons.sort_by_key(|exon| (exon.start, exon.end));
                tx.exons.dedup();
                ensure!(
                    !tx.exons
                        .windows(2)
                        .any(|exons| exons[0].end > exons[1].start),
                    "Transcript {id} has overlapping exons in the GTF."
                );
            }
            by_contig
                .entry(tx.contig.clone())
                .or_default()
                .push(id.clone());
        }
        fasta(
            genome,
            inputs.transcripts.is_empty(),
            check,
            |contig, length, bases| {
                let Some(transcripts) = by_contig.remove(contig) else {
                    return Ok(());
                };
                let mut sequence = Vec::new();
                for id in transcripts {
                    let tx = &annotation.transcripts[&id];
                    ensure!(
                        tx.span.end <= length,
                        "Transcript {id} ends past the FASTA sequence {contig}. Choose a genome and GTF from the same assembly."
                    );
                    if inputs.transcripts.is_empty() {
                        sequence.clear();
                        for exon in &tx.exons {
                            sequence.extend_from_slice(&bases[exon.clone()]);
                        }
                        if tx.strand == Strand('-') {
                            sequence.reverse();
                            sequence.iter_mut().for_each(|b| *b = complement(*b));
                        }
                        let full = tx
                            .version
                            .as_ref()
                            .filter(|_| !id.contains('.'))
                            .map(|v| format!("{id}.{v}"));
                        emit(
                            &mut ids,
                            &mut used_genes,
                            &mut output,
                            &annotation,
                            full.as_deref().unwrap_or(&id),
                            tx,
                            &sequence,
                        )?;
                    }
                }
                Ok(())
            },
        )?;
        if let Some((name, _)) = by_contig.first_key_value() {
            bail!(
                "The GTF names sequence {name}, which is missing from the genome FASTA. Choose files from the same assembly with matching sequence names."
            );
        }
    }
    let mut annotated = HashSet::new();
    for input in &inputs.transcripts {
        fasta(input, true, check, |id, _, bases| {
            let id = id.split('|').next().unwrap_or(id);
            let (annotation_id, tx) = annotation.transcript(id)?;
            ensure!(
                annotated.insert(annotation_id.to_owned()),
                "More than one FASTA record matches transcript {annotation_id}."
            );
            emit(
                &mut ids,
                &mut used_genes,
                &mut output,
                &annotation,
                id,
                tx,
                bases,
            )
        })?;
    }
    ensure!(
        !ids.is_empty(),
        "None of the annotated transcript sequences has the 31 bases needed for the index."
    );
    if let Some(mut output) = output {
        output.fasta.flush()?;
        output.annotation.flush()?;
    }
    Ok(Counts {
        transcripts: ids.len(),
        genes: used_genes.len(),
    })
}
