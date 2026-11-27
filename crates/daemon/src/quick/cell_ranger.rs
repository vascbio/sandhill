//! The filtered gene expression files that may be brought into a guided project.

use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};
use flate2::read::MultiGzDecoder;
use sandhill_proto::{GuidedInput, GuidedInputRole, hex};
use sha2::{Digest, Sha256};

pub(super) const FILTERED: &str = "filtered_feature_bc_matrix";
pub(super) const FILTERED_H5: &str = "filtered_feature_bc_matrix.h5";
const RAW: &str = "This is the raw matrix, with empty droplets. Choose filtered_feature_bc_matrix.";
const MAX_FILTERED_BARCODES: u64 = 100_000;

/// Inspect dimensions only. Do not inflate a whole Matrix Market file or
/// read the possibly large barcode dataset from HDF5 into memory.
pub(super) fn check_downloaded_matrix(path: &Path) -> Result<()> {
    let count = if is_h5(path) {
        h5_barcodes(path).context("Couldn't read the barcodes in the Cell Ranger .h5 file.")?
    } else {
        mex_barcodes(&path.join("matrix.mtx.gz"))
            .context("Couldn't read the dimensions in the Cell Ranger matrix header.")?
    };
    ensure!(count <= MAX_FILTERED_BARCODES, "{RAW}");
    Ok(())
}

fn mex_barcodes(path: &Path) -> Result<u64> {
    let mut reader = BufReader::new(MultiGzDecoder::new(fs::File::open(path)?).take(1024 * 1024));
    let mut line = String::new();
    reader.read_line(&mut line)?;
    ensure!(
        line.starts_with("%%MatrixMarket matrix coordinate "),
        "Not a Matrix Market coordinate matrix"
    );
    loop {
        line.clear();
        if reader.read_line(&mut line)? == 0 {
            bail!("Matrix Market dimensions are missing");
        }
        let row = line.trim();
        if !row.is_empty() && !row.starts_with('%') {
            let mut fields = row.split_ascii_whitespace();
            let features: u64 = fields.next().context("Missing feature count")?.parse()?;
            let barcodes: u64 = fields.next().context("Missing barcode count")?.parse()?;
            let _: u64 = fields
                .next()
                .context("Missing matrix entry count")?
                .parse()?;
            ensure!(
                features > 0 && barcodes > 0 && fields.next().is_none(),
                "Invalid matrix dimensions"
            );
            return Ok(barcodes);
        }
    }
}

fn h5_barcodes(path: &Path) -> Result<u64> {
    let file = hdf5_pure::File::open_streaming(path)?;
    let root = file.root();
    let matrix = match root.group("matrix") {
        Ok(group) => group,
        Err(hdf5_pure::Error::Format(hdf5_pure::FormatError::PathNotFound(_))) => {
            let names = root.groups()?;
            let [genome] = names.as_slice() else {
                bail!("Choose an HDF5 matrix containing a single genome.");
            };
            root.group(genome)?
        }
        Err(err) => return Err(err.into()),
    };
    let shape = matrix.dataset("barcodes")?.shape()?;
    let [count] = shape.as_slice() else {
        bail!("Invalid barcode array dimensions");
    };
    ensure!(*count > 0, "The barcode array is empty");
    Ok(*count)
}

fn raw_name(name: &str) -> bool {
    [
        "raw_feature_bc_matrix",
        "raw_feature_bc_matrix.h5",
        "raw_gene_bc_matrices",
        "raw_gene_bc_matrices_h5.h5",
    ]
    .iter()
    .any(|raw| name.eq_ignore_ascii_case(raw))
}

pub(super) fn reject_raw(path: &Path) -> Result<()> {
    if path.iter().filter_map(|part| part.to_str()).any(raw_name) {
        bail!("{RAW}");
    }
    Ok(())
}

pub(super) fn is_h5(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("h5"))
        && path.is_file()
}

/// The three filenames, in name order, with the same preference as the R reader.
pub(super) fn matrix_files(dir: &Path) -> Option<[&'static str; 3]> {
    let find = |names: &[&'static str]| names.iter().copied().find(|name| dir.join(name).is_file());
    let mut files = [
        find(&["barcodes.tsv", "barcodes.tsv.gz"])?,
        find(&["features.tsv", "features.tsv.gz", "genes.tsv"])?,
        find(&["matrix.mtx", "matrix.mtx.gz"])?,
    ];
    files.sort_unstable();
    Some(files)
}

pub(super) struct Matrix {
    path: PathBuf,
    files: Option<[&'static str; 3]>,
}

impl Matrix {
    pub(super) fn resolve(input: &str) -> Result<Self> {
        let choose = || {
            format!(
                "Choose a filtered Cell Ranger .h5 file, matrix folder, outs folder or run folder. {input} isn't one."
            )
        };
        let path = Path::new(input);
        if !path.is_absolute() {
            bail!("{} isn't a full path. {}", path.display(), choose());
        }
        reject_raw(path)?;
        reject_raw(&path.canonicalize().with_context(choose)?)?;
        let (path, files) = if is_h5(path) {
            (path.to_path_buf(), None)
        } else {
            let outs = if path.file_name().is_some_and(|name| name == "outs") {
                Some(path.to_path_buf())
            } else if path.join("outs").is_dir() {
                Some(path.join("outs"))
            } else {
                None
            };
            if let Some(outs) = outs {
                let h5 = outs.join(FILTERED_H5);
                let folder = outs.join(FILTERED);
                if is_h5(&h5) {
                    (h5, None)
                } else if let Some(files) = matrix_files(&folder) {
                    (folder, Some(files))
                } else {
                    reject_unfiltered_folder(&outs)?;
                    bail!("{}", choose());
                }
            } else if let Some(files) = matrix_files(path) {
                (path.to_path_buf(), Some(files))
            } else if path.is_dir() {
                reject_unfiltered_folder(path)?;
                let mut matrix = None;
                for entry in fs::read_dir(path)? {
                    let entry = entry?.path();
                    if let Some(files) = matrix_files(&entry) {
                        if matrix.is_some() {
                            bail!(
                                "{} has more than one matrix folder. Choose the filtered matrix for one genome.",
                                path.display()
                            );
                        }
                        matrix = Some((entry, Some(files)));
                    }
                }
                matrix.with_context(choose)?
            } else {
                bail!("{}", choose());
            }
        };
        reject_raw(&path.canonicalize()?)?;
        if let Some(files) = files {
            for name in files {
                reject_raw(&path.join(name).canonicalize()?)?;
            }
        }
        Ok(Self { path, files })
    }

    pub(super) fn sample_name(&self) -> String {
        let dirs = if self.files.is_some() {
            self.path.as_path()
        } else {
            self.path.parent().unwrap_or(&self.path)
        };
        let run = dirs
            .ancestors()
            .find(|path| path.file_name().is_some_and(|name| name == "outs"))
            .and_then(Path::parent)
            .and_then(Path::file_name);
        let name = run.or_else(|| {
            dirs.ancestors().find_map(|dir| {
                let name = dir.file_name()?;
                let generic = matches!(
                    name.to_str(),
                    Some("outs" | FILTERED | "filtered_gene_bc_matrices")
                ) || name.to_str().is_some_and(genome_name);
                (!(generic || dir == dirs && self.only_matrix_in(dir))).then_some(name)
            })
        });
        let safe: String = name
            .unwrap_or_default()
            .to_string_lossy()
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-') {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let safe = safe.trim_start_matches('.');
        if safe.is_empty() { "sample" } else { safe }.to_owned()
    }

    fn only_matrix_in(&self, dir: &Path) -> bool {
        fs::read_dir(dir).is_ok_and(|mut entries| {
            entries.all(|entry| {
                entry.is_ok_and(|entry| match &self.files {
                    Some(files) => files.iter().any(|name| entry.file_name() == *name),
                    None => entry.path() == self.path,
                })
            })
        })
    }

    pub(super) fn link_to(self, data: &Path, sample: String) -> Result<GuidedInput> {
        let dir = data.join(&sample);
        fs::create_dir(&dir)?;
        let basename = if self.files.is_some() {
            FILTERED
        } else {
            FILTERED_H5
        };
        let source = self.path.canonicalize()?;
        let dest = dir.join(basename);
        symlink(&source, &dest)
            .with_context(|| format!("cannot link {} into the analysis", source.display()))?;
        Ok(GuidedInput {
            bytes: None,
            role: GuidedInputRole::CellRanger,
            file: format!("data/{sample}/{basename}"),
            sha256: matrix_sha256(&dest, self.files)?,
            source: source.to_string_lossy().into_owned(),
            downloaded: None,
            sample: Some(sample),
        })
    }
}

fn reject_unfiltered_folder(dir: &Path) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        if entry?.file_name().to_str().is_some_and(raw_name) {
            bail!("{RAW}");
        }
    }
    Ok(())
}

fn genome_name(name: &str) -> bool {
    [
        "hg", "grch", "mm", "grcm", "rn", "danrer", "dm", "ce", "saccer",
    ]
    .iter()
    .any(|prefix| {
        name.get(..prefix.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
            && name
                .as_bytes()
                .get(prefix.len())
                .is_some_and(u8::is_ascii_digit)
    })
}

/// Hash the files the R reader uses, with the same names and byte order as
/// a copied matrix. In an H5 matrix the bytes alone are the input.
pub(super) fn matrix_sha256(path: &Path, files: Option<[&str; 3]>) -> Result<String> {
    let mut hash = Sha256::new();
    if let Some(files) = files {
        for name in files {
            hash.update(name.as_bytes());
            super::hash_file(&mut hash, &path.join(name))?;
        }
    } else {
        super::hash_file(&mut hash, path)?;
    }
    Ok(hex(&hash.finalize()))
}
