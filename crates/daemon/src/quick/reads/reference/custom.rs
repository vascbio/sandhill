//! A reviewed copy of the user's own reference inputs. Paths supplied by
//! the user are never used as destinations or removed.

use std::fs::{self, File};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use sandhill_proto::{
    ReadsReferenceCheck, ReadsReferenceFile, ReadsReferenceInput, ReadsReferenceOrigin,
    ReadsReferenceRole as Role, hex,
};
use sha2::{Digest, Sha256};

use super::annotation::{self, Inputs};
use crate::quick::guided;

pub(super) const CELL_INPUTS: &str =
    "Single-cell counting needs a genome FASTA and a GTF annotation so it can count introns.";

pub(super) fn require_cell_inputs(input: &ReadsReferenceInput) -> Result<()> {
    ensure!(
        matches!(input, ReadsReferenceInput::Files { genome: Some(genome), annotation, transcripts: None, .. }
            if !genome.trim().is_empty() && !annotation.trim().is_empty()),
        "{CELL_INPUTS}"
    );
    Ok(())
}

fn name(role: Role) -> &'static str {
    match role {
        Role::Genome => "genome.fa",
        Role::Annotation => "annotation.gtf",
        Role::Transcripts => "transcripts.fa",
    }
}

pub(super) fn choose(
    input: &ReadsReferenceInput,
) -> Result<(ReadsReferenceOrigin, Vec<ReadsReferenceFile>)> {
    let ReadsReferenceInput::Files {
        name: label,
        genome,
        annotation,
        transcripts,
    } = input
    else {
        anyhow::bail!("Choose your own reference files first.");
    };
    let label = label.trim();
    ensure!(
        !label.is_empty() && label.chars().count() <= 120 && !label.chars().any(char::is_control),
        "Give this reference a name of up to 120 characters."
    );
    ensure!(
        genome.is_some() || transcripts.is_some(),
        "Choose a genome FASTA or a transcript FASTA, as well as the GTF annotation."
    );
    let mut files = Vec::new();
    for (role, path) in [
        (Role::Annotation, Some(annotation)),
        (Role::Genome, genome.as_ref()),
        (Role::Transcripts, transcripts.as_ref()),
    ] {
        let Some(path) = path else {
            continue;
        };
        if path.trim().is_empty() {
            anyhow::bail!("Choose the {} file.", name(role));
        }
        let path = crate::files::resolve(path)?
            .canonicalize()
            .with_context(|| format!("Couldn't find the reference file {path}."))?;
        let meta = fs::metadata(&path)?;
        ensure!(
            meta.is_file() && meta.len() > 0,
            "Choose a nonempty reference file for {}.",
            name(role)
        );
        let mut file =
            File::open(&path).with_context(|| format!("Couldn't read {}.", path.display()))?;
        let input = path
            .to_str()
            .context("Choose a reference file with a text path.")?;
        ensure!(
            !files
                .iter()
                .any(|file: &ReadsReferenceFile| file.input.as_deref() == Some(input)),
            "Choose a separate file for each part of the reference."
        );
        let compressed = annotation::gzip(&mut file)?;
        let sha = guided::file_sha256(&path)?;
        files.push(ReadsReferenceFile {
            name: format!("{}{}", name(role), if compressed { ".gz" } else { "" }),
            url: String::new(),
            md5: String::new(),
            bytes: meta.len(),
            ready: false,
            sha256: Some(sha),
            role: Some(role),
            input: Some(input.into()),
        });
    }
    let origin = ReadsReferenceOrigin::Files {
        name: label.into(),
        fingerprint: fingerprint(label, &files)?,
    };
    Ok((origin, files))
}

pub(super) fn fingerprint(label: &str, files: &[ReadsReferenceFile]) -> Result<String> {
    let pins: Vec<_> = files
        .iter()
        .map(|f| (&f.name, f.role, &f.sha256, f.bytes))
        .collect();
    Ok(hex(&Sha256::digest(serde_json::to_vec(&(label, pins))?)))
}

pub(super) fn validate_pins(name: &str, digest: &str, files: &[ReadsReferenceFile]) -> Result<()> {
    let role = |at: usize| files.get(at).and_then(|f| f.role);
    ensure!(
        role(0) == Some(Role::Annotation)
            && matches!(
                (role(1), role(2), files.len()),
                (Some(Role::Genome | Role::Transcripts), None, 2)
                    | (Some(Role::Genome), Some(Role::Transcripts), 3)
            ),
        "The reference file list changed. Review the files again."
    );
    for file in files {
        let expected = match file.role {
            Some(role) => self::name(role),
            None => unreachable!("checked role"),
        };
        ensure!(
            (file.name == expected || file.name == format!("{expected}.gz"))
                && file
                    .input
                    .as_deref()
                    .is_some_and(|p| Path::new(p).is_absolute())
                && file.url.is_empty()
                && file.md5.is_empty()
                && file.sha256.as_ref().is_some_and(
                    |hash| hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit())
                )
                && file.bytes > 0,
            "The reference file list changed. Review the files again."
        );
    }
    ensure!(
        fingerprint(name, files)? == digest,
        "The reference files changed. Review the count again."
    );
    Ok(())
}

pub(super) fn inspect(choice: &ReadsReferenceInput, single_cell: bool) -> ReadsReferenceCheck {
    let checked = || {
        if single_cell {
            require_cell_inputs(choice)?;
        }
        choose(choice)
    };
    let files = match checked() {
        Ok((_, files)) => files,
        Err(error) => {
            return ReadsReferenceCheck {
                problems: vec![error.to_string()],
                ..Default::default()
            };
        }
    };
    let result = {
        let at = |role| {
            files
                .iter()
                .find(|f| f.role == Some(role))
                .and_then(|f| f.input.as_deref())
                .map(PathBuf::from)
        };
        let annotation = at(Role::Annotation).expect("custom annotation");
        let genome = at(Role::Genome);
        if single_cell {
            super::cells::inspect(genome.as_deref().expect("checked genome"), &annotation)
        } else {
            annotation::prepare(
                &Inputs {
                    annotation,
                    genome,
                    transcripts: at(Role::Transcripts).into_iter().collect(),
                },
                None,
                &|| Ok(()),
            )
        }
    };
    match result {
        Ok(counts) => ReadsReferenceCheck {
            files,
            transcripts: Some(counts.transcripts),
            genes: Some(counts.genes),
            problems: Vec::new(),
        },
        Err(error) => ReadsReferenceCheck {
            files,
            problems: vec![error.to_string()],
            ..Default::default()
        },
    }
}

pub(super) fn copy(
    file: &ReadsReferenceFile,
    destination: &Path,
    part: &Path,
    check: &dyn Fn() -> Result<()>,
    mut progress: impl FnMut(u64) -> Result<()>,
) -> Result<()> {
    use std::io::{Read, Write};
    let path = file
        .input
        .as_deref()
        .context("No source was chosen for this reference file.")?;
    ensure!(
        fs::symlink_metadata(path).is_ok_and(|meta| meta.is_file()),
        "Couldn't find the reference file {path}. Put it back or choose it again."
    );
    let mut input = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .with_context(|| {
            format!("Couldn't read the reference file {path}. Put it back or choose it again.")
        })?;
    ensure!(
        input.metadata()?.is_file(),
        "Choose a regular file for {path}."
    );
    let mut temporary = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(part)?;
    let mut data = vec![0; 1024 * 1024];
    let mut digest = Sha256::new();
    let mut bytes = 0;
    loop {
        check()?;
        let n = input.read(&mut data)?;
        if n == 0 {
            break;
        }
        bytes += n as u64;
        ensure!(
            bytes <= file.bytes,
            "{path} changed after the review. Review the reference files again."
        );
        digest.update(&data[..n]);
        temporary.write_all(&data[..n])?;
        progress(bytes)?;
    }
    ensure!(
        bytes == file.bytes && file.sha256.as_deref() == Some(&hex(&digest.finalize())),
        "{path} changed after the review. Review the reference files again."
    );
    temporary.sync_all()?;
    fs::rename(part, destination)?;
    Ok(())
}
