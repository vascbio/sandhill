//! The *E. coli* K-12 MG1655 genome for a CUT&RUN or CUT&Tag spike-in
//! (`docs/design/chip-cut-plan.md`, section 5; Juanjose, 2026-12-08, Q976).
//! Fetched only when a person names *E. coli* DNA in Your reads, once per
//! reference folder, from NCBI's RefSeq, checked against the MD5 NCBI
//! publishes for it (read on 2026-12-09). Its reads are only counted:
//! nf-core/cutandrun builds its small Bowtie2 index in each run.

use std::fs;
use std::io::{Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use md5::{Digest, Md5};
use sandhill_proto::AtacReferenceFile;

use crate::quick::download;

/// NCBI's RefSeq assembly GCF_000005845.2 (ASM584v2): NC_000913.3,
/// 4,641,652 bases.
pub(in crate::quick::reads) const URL: &str = "https://ftp.ncbi.nlm.nih.gov/genomes/all/GCF/000/005/845/GCF_000005845.2_ASM584v2/GCF_000005845.2_ASM584v2_genomic.fna.gz";
const NAME: &str = "GCF_000005845.2_ASM584v2_genomic.fna.gz";
const MD5: &str = "c13d459b5caa702ff7e1f26fe44b8ad7";
const BYTES: u64 = 1_379_902;

/// The spike-in genome's folder: beside the releases in the reference
/// folder, shared by every release and analysis.
pub(in crate::quick::reads) fn folder(release: &Path) -> PathBuf {
    release
        .parent()
        .unwrap_or(release)
        .join("spike-in/ecoli-k12-mg1655")
}

fn path(release: &Path) -> PathBuf {
    folder(release).join(NAME)
}

fn md5_of(path: &Path) -> Option<String> {
    let mut file = fs::File::open(path).ok()?;
    let mut digest = Md5::new();
    let mut buffer = vec![0; 256 * 1024];
    loop {
        let n = file.read(&mut buffer).ok()?;
        if n == 0 {
            break;
        }
        digest.update(&buffer[..n]);
    }
    Some(sandhill_proto::hex(&digest.finalize()))
}

/// The review's line for the genome: ready once fetched and checked.
pub(in crate::quick::reads) fn genome_file(release: &Path) -> AtacReferenceFile {
    let at = path(release);
    AtacReferenceFile {
        label: super::atac::SPIKE_GENOME.into(),
        path: at.to_string_lossy().into_owned(),
        source: URL.into(),
        sha256: None,
        bytes: Some(BYTES),
        ready: fs::metadata(&at).is_ok_and(|meta| meta.len() == BYTES)
            && md5_of(&at).as_deref() == Some(MD5),
    }
}

/// Fetches the genome once, checked against NCBI's MD5, and returns its
/// path; a copy already checked is used as it is.
pub(in crate::quick::reads) fn fetch(
    release: &Path,
    check: &dyn Fn() -> Result<()>,
) -> Result<PathBuf> {
    let at = path(release);
    if genome_file(release).ready {
        return Ok(at);
    }
    let parent = folder(release);
    fs::create_dir_all(&parent)
        .with_context(|| format!("Sandhill couldn't make {}.", parent.display()))?;
    let part = parent.join(format!(".{NAME}.part"));
    let agent = download::agent();
    let fetched = download::retry(
        || -> Result<()> {
            check()?;
            let response = agent
                .get(URL)
                .call()
                .context("NCBI didn't send the E. coli genome.")?;
            let mut body = download::Body::open(response)?;
            let mut output = fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .mode(0o644)
                .custom_flags(libc::O_NOFOLLOW)
                .open(&part)?;
            let mut digest = Md5::new();
            let mut buffer = vec![0; 256 * 1024];
            loop {
                check()?;
                let n = body.read(&mut buffer)?;
                if n == 0 {
                    break;
                }
                ensure!(
                    body.bytes <= BYTES,
                    "NCBI's E. coli genome is larger than the pinned file."
                );
                digest.update(&buffer[..n]);
                output.write_all(&buffer[..n])?;
            }
            body.complete("NCBI's E. coli genome ended early.")?;
            output.sync_all()?;
            ensure!(
                sandhill_proto::hex(&digest.finalize()) == MD5,
                "NCBI's E. coli genome doesn't match its checksum."
            );
            Ok(())
        },
        download::http_busy,
        || {
            std::thread::sleep(std::time::Duration::from_secs(5));
            Ok(())
        },
    );
    if let Err(error) = fetched {
        let _ = fs::remove_file(&part);
        return Err(error);
    }
    fs::rename(&part, &at)?;
    Ok(at)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_genome_sits_beside_the_releases_and_is_ready_only_when_checked() {
        let root = crate::quick::test_common::tempdir().unwrap();
        let release = root.path().join("human-50");
        fs::create_dir(&release).unwrap();
        let file = genome_file(&release);
        assert_eq!(
            Path::new(&file.path),
            root.path()
                .join("spike-in/ecoli-k12-mg1655")
                .join(NAME)
                .as_path()
        );
        assert!(!file.ready);
        // A file of the right size but other bytes isn't the genome.
        fs::create_dir_all(folder(&release)).unwrap();
        fs::write(&file.path, vec![b'N'; BYTES as usize]).unwrap();
        assert!(!genome_file(&release).ready);
        assert_eq!(file.source, URL);
    }
}
