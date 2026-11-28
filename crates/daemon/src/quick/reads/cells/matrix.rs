//! Convert simpleaf's spliced, unspliced and ambiguous counts into one
//! whole-number gene-by-barcode matrix. Both output folders use the same genes.

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::Path;

use anyhow::{Context, Result, ensure};
use flate2::{Compression, write::GzEncoder};
use sandhill_proto::{ReadsCellMetrics, ReadsKit, ReadsQualitySample};
use serde::Deserialize;

use super::finding::{self, Droplet};

pub(in crate::quick) const FILTERED: &str = "filtered_feature_bc_matrix";
pub(in crate::quick) const RAW: &str = "raw_feature_bc_matrix";

#[derive(Default, Deserialize)]
pub(super) struct Mapping {
    #[serde(rename = "num_reads")]
    pub reads: u64,
    #[serde(rename = "percent_mapped", deserialize_with = "decimal")]
    pub percent_mapped: f64,
}

fn decimal<'de, D: serde::Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Number {
        Text(String),
        Float(f64),
    }
    match Number::deserialize(d)? {
        Number::Text(n) => n.parse().map_err(serde::de::Error::custom),
        Number::Float(n) => Ok(n),
    }
}

pub(super) fn mapping(output: &Path) -> Result<Mapping> {
    let path = output.join("af_map/map_info.json");
    Ok(serde_json::from_reader(BufReader::new(File::open(path)?))?)
}

fn read_features(output: &Path, mut read: impl FnMut(&str, u64) -> Result<()>) -> Result<()> {
    let at = output.join("af_quant/featureDump.txt");
    let mut file = BufReader::new(File::open(at)?).lines();
    let header = file
        .next()
        .transpose()?
        .context("Missing alevin-fry per-barcode read counts.")?;
    let index = header
        .split('\t')
        .position(|col| col == "MappedReads")
        .context("Missing the MappedReads field.")?;
    for line in file {
        let line = line?;
        let mut cols = line.split('\t');
        let barcode = cols.next().context("Missing a barcode.")?;
        let reads = cols
            .nth(index.saturating_sub(1))
            .context("Missing a barcode's mapped reads.")?
            .parse()?;
        read(barcode, reads)?;
    }
    Ok(())
}

pub(super) fn placed_reads(output: &Path) -> Result<u64> {
    let mut total = 0;
    read_features(output, |_, reads| {
        total += reads;
        Ok(())
    })?;
    Ok(total)
}

struct Counts {
    genes: Vec<String>,
    barcodes: Vec<String>,
    molecules: Vec<Droplet>,
}

impl Counts {
    fn read(at: &Path, stop: &dyn Fn() -> Result<()>) -> Result<Self> {
        let names = |path: &str| -> Result<Vec<String>> {
            let mut names = Vec::new();
            for (i, line) in BufReader::new(File::open(at.join(path))?)
                .lines()
                .enumerate()
            {
                if i.is_multiple_of(8192) {
                    stop()?;
                }
                names.push(line?);
            }
            Ok(names)
        };
        let barcodes = names("quants_mat_rows.txt")?;
        let mut unique = HashSet::with_capacity(barcodes.len());
        for barcode in &barcodes {
            ensure!(
                barcode.len() == 16
                    && barcode
                        .bytes()
                        .all(|b| matches!(b, b'A' | b'C' | b'G' | b'T'))
                    && unique.insert(barcode),
                "Simpleaf produced an invalid or repeated barcode."
            );
        }
        let columns = names("quants_mat_cols.txt")?;
        let genes = columns.len() / 3;
        ensure!(
            genes > 0 && columns.len() == 3 * genes,
            "Simpleaf did not write three count types per gene."
        );
        for i in 0..genes {
            let id = &columns[i];
            ensure!(
                !id.is_empty()
                    && !id.contains(['\t', '\n', '\r'])
                    && columns[i + genes].strip_suffix("-U") == Some(id)
                    && columns[i + 2 * genes].strip_suffix("-A") == Some(id),
                "Simpleaf's gene columns no longer follow the expected layout."
            );
        }
        ensure!(
            columns[..genes].iter().collect::<HashSet<_>>().len() == genes,
            "Simpleaf repeated a gene ID."
        );

        let mut reader = BufReader::new(File::open(at.join("quants_mat.mtx"))?).lines();
        let header = reader
            .next()
            .transpose()?
            .context("No simpleaf count table.")?;
        ensure!(
            matches!(
                header.as_str(),
                "%%MatrixMarket matrix coordinate real general"
                    | "%%MatrixMarket matrix coordinate integer general"
            ),
            "Unexpected simpleaf count table format."
        );
        let dimension = loop {
            let row = reader
                .next()
                .transpose()?
                .context("No count table dimensions.")?;
            if !row.starts_with('%') {
                break row;
            }
        };
        let (rows, cols, entries) = fields(&dimension)?;
        ensure!(
            rows.parse::<usize>()? == barcodes.len() && cols.parse::<usize>()? == columns.len(),
            "Simpleaf's count table and labels have different sizes."
        );
        let expected = entries.parse::<usize>()?;
        let mut molecules = vec![Vec::<(u32, u32)>::new(); barcodes.len()];
        let mut entries = 0_usize;
        for row in reader {
            if entries.is_multiple_of(65_536) {
                stop()?;
            }
            let row = row?;
            let (barcode, gene, count) = fields(&row)?;
            let barcode = barcode
                .parse::<usize>()?
                .checked_sub(1)
                .context("Invalid barcode row.")?;
            let gene = gene
                .parse::<usize>()?
                .checked_sub(1)
                .context("Invalid gene column.")?;
            ensure!(
                barcode < molecules.len() && gene < columns.len(),
                "A count is outside the matrix."
            );
            let count = count.parse::<f64>()?;
            ensure!(
                (0.0..=f64::from(u32::MAX)).contains(&count) && count.fract() == 0.0,
                "Simpleaf wrote a count that isn't a nonnegative whole number."
            );
            if count != 0.0 {
                molecules[barcode].push(((gene % genes).try_into()?, count as u32));
            }
            entries += 1;
        }
        ensure!(entries == expected, "Simpleaf's count table is incomplete.");
        for (i, droplet) in molecules.iter_mut().enumerate() {
            if i.is_multiple_of(2048) {
                stop()?;
            }
            droplet.sort_unstable_by_key(|&(gene, _)| gene);
            let mut written = 0;
            for next in 0..droplet.len() {
                let (gene, count) = droplet[next];
                if written > 0 && droplet[written - 1].0 == gene {
                    let total = &mut droplet[written - 1].1;
                    *total = total
                        .checked_add(count)
                        .context("A gene's molecule count is too large.")?;
                } else {
                    droplet[written] = (gene, count);
                    written += 1;
                }
            }
            droplet.truncate(written);
        }
        Ok(Self {
            genes: columns.into_iter().take(genes).collect(),
            barcodes,
            molecules,
        })
    }

    fn write(
        &self,
        output: &Path,
        samples: &[usize],
        symbols: &HashMap<String, String>,
        stop: &dyn Fn() -> Result<()>,
    ) -> Result<()> {
        fs::create_dir(output)?;
        let mut genes = gz(&output.join("features.tsv.gz"))?;
        for gene in &self.genes {
            let symbol = symbols.get(gene).unwrap_or(gene);
            writeln!(genes, "{gene}\t{symbol}\tGene Expression")?;
        }
        genes.finish()?.flush()?;
        let mut barcodes = gz(&output.join("barcodes.tsv.gz"))?;
        let mut matrix = gz(&output.join("matrix.mtx.gz"))?;
        let entries: usize = samples.iter().map(|&i| self.molecules[i].len()).sum();
        writeln!(matrix, "%%MatrixMarket matrix coordinate integer general")?;
        writeln!(matrix, "{} {} {entries}", self.genes.len(), samples.len())?;
        for (col, &i) in samples.iter().enumerate() {
            if col.is_multiple_of(1024) {
                stop()?;
            }
            writeln!(barcodes, "{}-1", self.barcodes[i])?;
            for &(gene, count) in &self.molecules[i] {
                writeln!(matrix, "{} {} {count}", gene + 1, col + 1)?;
            }
        }
        matrix.finish()?.flush()?;
        barcodes.finish()?.flush()?;
        Ok(())
    }
}

fn fields(line: &str) -> Result<(&str, &str, &str)> {
    let mut words = line.split_ascii_whitespace();
    match (words.next(), words.next(), words.next(), words.next()) {
        (Some(a), Some(b), Some(c), None) => Ok((a, b, c)),
        _ => anyhow::bail!("Unexpected row in the simpleaf count table."),
    }
}

fn gz(path: &Path) -> Result<GzEncoder<BufWriter<File>>> {
    Ok(GzEncoder::new(
        BufWriter::new(File::create(path)?),
        Compression::fast(),
    ))
}

fn totals(droplet: &Droplet) -> u64 {
    droplet.iter().map(|&(_, count)| u64::from(count)).sum()
}

fn median(mut values: Vec<u64>) -> Option<f64> {
    values.sort_unstable();
    let high = values.len() / 2;
    let right = *values.get(high)? as f64;
    if values.len().is_multiple_of(2) {
        Some((values[high - 1] as f64 + right) / 2.0)
    } else {
        Some(right)
    }
}

pub(in crate::quick::reads) struct Export<'a> {
    pub name: &'a str,
    pub kit: ReadsKit,
    pub percent_valid_barcodes: f64,
    pub from: &'a Path,
    pub to: &'a Path,
    pub symbols: &'a Path,
    pub options: &'a finding::Options,
    pub stop: &'a dyn Fn() -> Result<()>,
}

impl Export<'_> {
    pub fn write(&self, finding: impl FnOnce() -> Result<()>) -> Result<ReadsQualitySample> {
        let matrix = Counts::read(&self.from.join("af_quant/alevin"), self.stop)?;
        finding()?;
        let calls = finding::find_cells(
            &matrix.molecules,
            matrix.genes.len(),
            self.options,
            self.stop,
        )?;
        (self.stop)()?;
        println!(
            "{}: {} barcodes passed the first cut at {} molecules. Tested {} more using {} empty droplets.",
            self.name,
            calls.ordmag_cells,
            calls.minimum_molecules,
            calls.tested_droplets,
            calls.ambient_droplets
        );
        let mapping = mapping(self.from)?;
        let mut cells = calls.cells;
        cells.sort_unstable_by_key(|&i| &matrix.barcodes[i]);
        let mut all: Vec<_> = (0..matrix.barcodes.len()).collect();
        all.sort_unstable_by_key(|&i| &matrix.barcodes[i]);
        let symbols: HashMap<_, _> = BufReader::new(File::open(self.symbols)?)
            .lines()
            .map(|row| -> Result<_> {
                let row = row?;
                let (id, name) = row.split_once('\t').context("Invalid gene name row.")?;
                Ok((id.to_owned(), name.to_owned()))
            })
            .collect::<Result<_>>()?;
        matrix.write(&self.to.join(RAW), &all, &symbols, self.stop)?;
        matrix.write(&self.to.join(FILTERED), &cells, &symbols, self.stop)?;

        let selected: HashSet<&str> = cells.iter().map(|&i| matrix.barcodes[i].as_str()).collect();
        let mut reads_in_cells = 0;
        let mut placed = 0;
        read_features(self.from, |barcode, reads| {
            placed += reads;
            if selected.contains(barcode) {
                reads_in_cells += reads;
            }
            Ok(())
        })?;

        let cell_molecules: Vec<_> = cells
            .iter()
            .map(|&i| totals(&matrix.molecules[i]))
            .collect();
        let called = cells.len();
        let cell_molecules_sum: u64 = cell_molecules.iter().sum();
        let mut ranks: Vec<_> = matrix
            .molecules
            .iter()
            .enumerate()
            .map(|(i, counts)| {
                (
                    totals(counts),
                    selected.contains(matrix.barcodes[i].as_str()),
                )
            })
            .collect();
        ranks.sort_unstable_by(|a, b| b.cmp(a));
        let clear_cliff = if called != 0 && called < ranks.len() {
            let window = (called / 20).max(1);
            let upper = ranks[called.saturating_sub(window)].0;
            let lower = ranks[(called + window).min(ranks.len() - 1)].0;
            upper >= lower.max(1).saturating_mul(2)
        } else {
            false
        };
        let mut file = BufWriter::new(File::create(self.to.join("barcode-rank.tsv"))?);
        writeln!(file, "rank\tmolecules\tcell")?;
        for (rank, &(count, cell)) in ranks.iter().enumerate() {
            if rank.is_multiple_of(8192) {
                (self.stop)()?;
            }
            writeln!(file, "{}\t{count}\t{}", rank + 1, u8::from(cell))?;
        }
        file.flush()?;
        Ok(ReadsQualitySample {
            sample: self.name.into(),
            paired: true,
            reads: Some(mapping.reads),
            counted: Some(placed),
            percent_counted: (mapping.reads > 0)
                .then(|| 100.0 * placed as f64 / mapping.reads as f64),
            cells: Some(ReadsCellMetrics {
                kit: self.kit,
                called,
                median_genes: median(
                    cells
                        .iter()
                        .map(|&i| matrix.molecules[i].len() as u64)
                        .collect(),
                ),
                median_molecules: median(cell_molecules),
                mean_reads: (called > 0).then(|| mapping.reads as f64 / called as f64),
                percent_valid_barcodes: self.percent_valid_barcodes,
                percent_reads_in_cells: (placed > 0)
                    .then(|| 100.0 * reads_in_cells as f64 / placed as f64),
                percent_saturation: (reads_in_cells > 0).then(|| {
                    100.0 * reads_in_cells.saturating_sub(cell_molecules_sum) as f64
                        / reads_in_cells as f64
                }),
                clear_cliff,
            }),
            ..ReadsQualitySample::default()
        })
    }
}
