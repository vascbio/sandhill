//! Combine separately counted libraries by giving each its own barcode suffix.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use flate2::read::MultiGzDecoder;
use sha2::{Digest, Sha256};

use super::super::{Sample, find, run::plain_dir};
use super::matrix::{FILTERED, RAW, gz};

const FOLDER: &str = "results/reads/samples";

/// Selection order fixes the suffix, even if an earlier library fails.
pub(in crate::quick::reads) fn groups(libraries: &[Sample]) -> Vec<(&str, Vec<&Sample>)> {
    let mut groups: Vec<(&str, Vec<&Sample>)> = Vec::new();
    let mut positions = HashMap::new();
    for library in libraries {
        let label = library.sample_name();
        let index = *positions.entry(label).or_insert_with(|| {
            groups.push((label, Vec::new()));
            groups.len() - 1
        });
        groups[index].1.push(library);
    }
    groups
}

/// Keep a published matrix immutable while a later Continue may add a library.
pub(in crate::quick::reads) fn publish(
    project: &Path,
    sample: &str,
    libraries: &[(usize, &Sample)],
    stop: &dyn Fn() -> Result<()>,
) -> Result<PathBuf> {
    ensure!(
        sample == find::sample_name(sample),
        "The sample name is invalid."
    );
    let root = project.join(FOLDER);
    plain_dir(&root)?;
    let root = root.join(sample);
    plain_dir(&root)?;
    let mut members = String::new();
    for (channel, library) in libraries {
        writeln!(members, "{channel}\t{}", library.name)?;
    }
    let id = sandhill_proto::hex(&Sha256::digest(members.as_bytes()));
    let dest = root.join(id);
    if dest.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        ensure!(
            fs::read_to_string(dest.join("libraries.tsv"))? == members
                && [FILTERED, RAW].into_iter().all(|matrix| {
                    crate::quick::cell_ranger::matrix_files(&dest.join(matrix)).is_some()
                }),
            "The joined counts for {sample} are incomplete."
        );
        return Ok(dest);
    }
    let staging = tempfile::tempdir_in(&root)?;
    for matrix in [FILTERED, RAW] {
        let parts: Vec<_> = libraries
            .iter()
            .map(|(channel, library)| {
                let path = project
                    .join("results/reads")
                    .join(&library.name)
                    .join(matrix);
                (*channel, path)
            })
            .collect();
        combine(&parts, &staging.path().join(matrix), stop)?;
    }
    fs::write(staging.path().join("libraries.tsv"), members)?;
    stop()?;
    fs::rename(staging.path(), &dest)?;
    Ok(dest)
}

fn read(path: &Path) -> Result<impl BufRead + use<>> {
    Ok(BufReader::new(MultiGzDecoder::new(File::open(path)?)))
}

fn triplet(line: &str) -> Result<[u64; 3]> {
    let mut fields = line.split_ascii_whitespace().map(str::parse);
    let values = [fields.next(), fields.next(), fields.next()];
    match values {
        [Some(Ok(a)), Some(Ok(b)), Some(Ok(c))] if fields.next().is_none() => Ok([a, b, c]),
        _ => anyhow::bail!("A count table has an invalid row."),
    }
}

struct Part {
    channel: usize,
    path: PathBuf,
    shape: [u64; 3],
}

const HEADER: &str = "%%MatrixMarket matrix coordinate integer general";

fn matrix(
    path: &Path,
) -> Result<(
    [u64; 3],
    impl Iterator<Item = std::io::Result<String>> + use<>,
)> {
    let mut lines = read(&path.join("matrix.mtx.gz"))?.lines();
    ensure!(
        lines.next().transpose()?.as_deref() == Some(HEADER),
        "A count table must contain whole numbers."
    );
    for line in lines.by_ref() {
        let line = line?;
        if !line.starts_with('%') {
            return Ok((triplet(&line)?, lines));
        }
    }
    anyhow::bail!("A count table is missing its dimensions.")
}

fn combine(paths: &[(usize, PathBuf)], dest: &Path, stop: &dyn Fn() -> Result<()>) -> Result<()> {
    fs::create_dir(dest)?;
    let first = &paths.first().context("No libraries were counted.")?.1;
    let mut features = Vec::new();
    read(&first.join("features.tsv.gz"))?.read_to_end(&mut features)?;
    fs::copy(first.join("features.tsv.gz"), dest.join("features.tsv.gz"))?;
    let genes = features.split_inclusive(|byte| *byte == b'\n').count() as u64;
    let mut parts = Vec::new();
    let mut columns = 0_u64;
    let mut entries = 0_u64;
    for (channel, path) in paths {
        stop()?;
        if path != first {
            let mut other = Vec::new();
            read(&path.join("features.tsv.gz"))?.read_to_end(&mut other)?;
            ensure!(
                features == other,
                "These libraries have different gene lists."
            );
        }
        let (shape, _) = matrix(path)?;
        ensure!(shape[0] == genes, "The matrix and feature counts differ.");
        columns = columns
            .checked_add(shape[1])
            .context("Too many barcodes in the joined counts.")?;
        entries = entries
            .checked_add(shape[2])
            .context("Too many entries in the joined counts.")?;
        parts.push(Part {
            channel: *channel,
            path: path.clone(),
            shape,
        });
    }

    let mut barcodes = gz(&dest.join("barcodes.tsv.gz"))?;
    let mut counts = gz(&dest.join("matrix.mtx.gz"))?;
    writeln!(counts, "{HEADER}\n{genes} {columns} {entries}")?;
    let mut offset = 0;
    for part in parts {
        let mut barcode_count = 0;
        for (i, line) in read(&part.path.join("barcodes.tsv.gz"))?
            .lines()
            .enumerate()
        {
            if i.is_multiple_of(8192) {
                stop()?;
            }
            let line = line?;
            let barcode = line
                .strip_suffix("-1")
                .context("A library barcode is missing its suffix.")?;
            writeln!(barcodes, "{barcode}-{}", part.channel)?;
            barcode_count += 1;
        }
        let (_, lines) = matrix(&part.path)?;
        let mut written = 0;
        for (i, line) in lines.enumerate() {
            if i.is_multiple_of(8192) {
                stop()?;
            }
            let [gene, barcode, value] = triplet(&line?)?;
            ensure!(
                (1..=genes).contains(&gene) && (1..=part.shape[1]).contains(&barcode),
                "A molecule count refers to an unknown gene or barcode."
            );
            writeln!(counts, "{gene} {} {value}", offset + barcode)?;
            written += 1;
        }
        ensure!(
            barcode_count == part.shape[1] && written == part.shape[2],
            "A library matrix is incomplete."
        );
        offset += part.shape[1];
    }
    barcodes.finish()?.flush()?;
    counts.finish()?.flush()?;
    Ok(())
}
