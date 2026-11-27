//! SCSA's local, pinned CellMarker reference. The review never uses the network.

use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use sandhill_proto::{
    GuidedKind, GuidedLanguage, SCSA_DATABASE, ScsaDatabaseState, ScsaDownloadPlan, hex,
};
use sha2::{Digest, Sha256};

use super::{guided, own, space};

const SOURCE: &str = "https://stacks.stanford.edu/file/cv694yk7414/pySCSA_2023_v2_plus.db";
pub(super) const BYTES: u64 = 14_772_644;
pub(super) const SHA256: &str = "a41d04e6cb54e8ce8389c8854b7b6862d83463535157fec3058ca5f255020c5a";
const MIN_FREE_MB: u64 = 15;

pub(super) fn destination(project: &Path) -> Result<PathBuf> {
    let directories = ["results", "results/genesets", "results/genesets/scsa"];
    for relative in directories {
        match project.join(relative).symlink_metadata() {
            Ok(info) if info.is_dir() => (),
            Err(error) if error.kind() == ErrorKind::NotFound => (),
            _ => {
                bail!("{relative} must be a folder inside this analysis to keep the SCSA database.")
            }
        }
    }
    Ok(project.join(SCSA_DATABASE))
}

fn matches_reference(bytes: &[u8]) -> bool {
    bytes.len() as u64 == BYTES && hex(&Sha256::digest(bytes)) == SHA256
}

fn local_state(file: &Path) -> Result<ScsaDatabaseState> {
    let opened = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(file);
    let file = match opened {
        Ok(file) => file,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(ScsaDatabaseState::Missing),
        Err(error) => {
            return Err(error)
                .context("The SCSA database must be a readable file in this analysis.");
        }
    };
    let metadata = file.metadata()?;
    ensure!(
        metadata.is_file(),
        "The SCSA database must be a regular file in this analysis."
    );
    if metadata.len() != BYTES {
        return Ok(ScsaDatabaseState::Invalid);
    }
    let mut bytes = Vec::with_capacity(BYTES as usize);
    file.take(BYTES + 1).read_to_end(&mut bytes)?;
    Ok(if matches_reference(&bytes) {
        ScsaDatabaseState::Ready
    } else {
        ScsaDatabaseState::Invalid
    })
}

pub(crate) fn plan(project: &Path) -> Result<ScsaDownloadPlan> {
    let analysis = guided::read(project)?;
    ensure!(
        analysis.kind == GuidedKind::SingleCell && analysis.language == GuidedLanguage::Python,
        "The SCSA database is for a guided single-cell analysis in Python."
    );
    let file = destination(project)?;
    let state = local_state(&file)?;
    let free_mb = own::free_mb(project).ok();
    let refused = free_mb
        .filter(|_| state != ScsaDatabaseState::Ready)
        .and_then(|free| space::check_free(free, MIN_FREE_MB).err())
        .map(|error| error.to_string());
    let reason = match state {
        ScsaDatabaseState::Missing => {
            "SCSA needs its marker database once. It works offline afterwards."
        }
        ScsaDatabaseState::Ready => "SCSA’s marker database is ready. It works offline.",
        ScsaDatabaseState::Invalid => {
            "The local SCSA database is incomplete or different from Sandhill’s copy. Download the checked copy to use SCSA offline."
        }
    };
    Ok(ScsaDownloadPlan {
        state,
        what: "SCSA marker database for human and mouse".into(),
        reason: reason.into(),
        file: file
            .to_str()
            .context("The SCSA database path can’t be read.")?
            .into(),
        source: SOURCE.into(),
        bytes: BYTES,
        sha256: SHA256.into(),
        free_mb,
        refused,
    })
}

pub(super) fn download(project: &Path) -> Result<()> {
    let plan = plan(project)?;
    if plan.state == ScsaDatabaseState::Ready {
        println!("{}", plan.reason);
        return Ok(());
    }
    if let Some(refused) = plan.refused {
        bail!("{refused}");
    }
    println!("Downloading the SCSA marker database (14.8 MB)…");
    let mut response = ureq::get(SOURCE)
        .config()
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(120)))
        .build()
        .call()
        .context("Couldn’t download the SCSA database from Stanford.")?;
    ensure!(
        response.status().is_success(),
        "Stanford didn’t return the SCSA database."
    );
    let mut bytes = Vec::with_capacity(BYTES as usize);
    response
        .body_mut()
        .as_reader()
        .take(BYTES + 1)
        .read_to_end(&mut bytes)?;
    ensure!(
        matches_reference(&bytes),
        "The download didn’t match Sandhill’s SCSA database. Try again."
    );

    let target = destination(project)?;
    let parent = target
        .parent()
        .context("The SCSA database folder is missing.")?;
    fs::create_dir_all(parent)?;
    if local_state(&destination(project)?)? != ScsaDatabaseState::Ready {
        let mut temp = tempfile::NamedTempFile::new_in(parent)?;
        temp.write_all(&bytes)?;
        temp.as_file().sync_all()?;
        temp.persist(&target)?;
    }
    println!("SCSA’s marker database is ready. It works offline.");
    Ok(())
}
