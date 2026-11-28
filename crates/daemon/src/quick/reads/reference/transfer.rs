//! Carry the pinned sources over the existing daemon connection. A partial
//! file is private to the receiver until its length and checksum agree.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use sandhill_proto::{
    READS_SEND_CHUNK, ReadsReferenceChunk, ReadsReferenceFetchPlan, ReadsReferenceFile,
    ReadsReferenceSend, ReadsReferenceSendFile, ReadsReferenceUsed,
};

use super::{SourceReceipt, Update};
use crate::quick::reads::{plan, run};

fn receiver(record: &Path, project: &Path) -> Result<SourceReceipt> {
    let plan = run::approved_plan(project)?
        .context("Review and start the count before sending its reference.")?;
    let reference = plan.reference.reference;
    let (release, _) = super::parts(&reference)?;
    let root = release
        .parent()
        .context("The reference folder has moved.")?;
    ensure!(
        super::all_roots(record)?
            .iter()
            .any(|folder| folder == root),
        "Choose the count's reference folder on this device before sending."
    );
    let pins = super::local_pins(root, &reference)?;
    ensure!(
        pins.reference == reference && super::same_files(&pins.files, &plan.reference.files),
        "The approved reference has changed. Review the count again."
    );
    Ok(pins)
}

fn source_folder(pins: &SourceReceipt) -> Result<PathBuf> {
    Ok(super::parts(&pins.reference)?.0.join("sources"))
}

fn managed(folder: &Path) -> bool {
    folder.parent().is_some_and(super::managed)
        && fs::symlink_metadata(folder).is_ok_and(|info| info.is_dir())
}

fn file<'a>(pins: &'a SourceReceipt, file: &str) -> Result<&'a ReadsReferenceFile> {
    pins.files
        .iter()
        .find(|pin| pin.name == file)
        .context("This file isn't part of the approved reference.")
}

pub(super) fn partial(folder: &Path, file: &ReadsReferenceFile) -> PathBuf {
    folder.join(format!(".{}.send-part", file.name))
}

fn state(folder: &Path, file: &ReadsReferenceFile) -> Result<ReadsReferenceSendFile> {
    let ready =
        managed(folder) && super::check_download(&folder.join(&file.name), file, &|| Ok(()))?;
    let received = if ready {
        file.bytes
    } else if managed(folder) {
        super::file_size(&partial(folder, file))
            .filter(|n| *n < file.bytes)
            .unwrap_or_default()
    } else {
        0
    };
    Ok(ReadsReferenceSendFile {
        name: file.name.clone(),
        bytes: file.bytes,
        received,
        ready,
    })
}

pub(crate) fn review(record: &Path, project: &Path) -> Result<ReadsReferenceSend> {
    review_pinned(receiver(record, project)?)
}

fn review_pinned(pins: SourceReceipt) -> Result<ReadsReferenceSend> {
    let folder = source_folder(&pins)?;
    let (release, _) = super::parts(&pins.reference)?;
    if managed(&folder)
        && pins
            .files
            .iter()
            .any(|file| super::file_size(&partial(&folder, file)) == Some(file.bytes))
        && let Ok(_lease) = super::release_lock(release, false)
    {
        for file in &pins.files {
            publish_complete_partial(&folder, file)?;
        }
    }
    let files = pins
        .files
        .iter()
        .map(|file| state(&folder, file))
        .collect::<Result<Vec<_>>>()?;
    let needed = files.iter().map(|f| f.bytes - f.received).sum();
    let space = plan::disk_space(&folder, super::purpose(&pins.reference), needed)?;
    Ok(ReadsReferenceSend {
        files,
        reference: pins.reference,
        space,
    })
}

pub(crate) fn plan_fetch(
    record: &Path,
    reference: &ReadsReferenceUsed,
) -> Result<ReadsReferenceFetchPlan> {
    let root = super::root(record)?;
    let mut pins = super::local_pins(&root, reference)?;
    let folder = source_folder(&pins)?;
    for file in &mut pins.files {
        file.ready = state(&folder, file)?.ready;
    }
    let download_bytes = pins
        .files
        .iter()
        .filter(|file| !file.ready)
        .map(|file| file.bytes)
        .sum();
    let space = plan::disk_space(&folder, super::purpose(&pins.reference), download_bytes)?;
    let mut problems = Vec::new();
    if download_bytes > 0 && !super::writable(&root) {
        problems.push(format!(
            "Sandhill can't write to {}. Choose another reference folder.",
            root.display()
        ));
    }
    if download_bytes > 0 && !space.enough {
        problems.push(plan::disk_problem(&space));
    }
    Ok(ReadsReferenceFetchPlan {
        reference: pins.reference,
        files: pins.files,
        download_bytes,
        space,
        problems,
    })
}

pub(crate) fn fetch(record: &Path, reference: &ReadsReferenceUsed) -> Result<()> {
    let pins = super::local_pins(&super::root(record)?, reference)?;
    ensure!(
        pins.reference == *reference,
        "The reference folder changed. Review the Mac download again."
    );
    super::fetch_sources(pins, &mut |update| {
        match update {
            Update::Waiting => println!("Checking the published reference files."),
            Update::Download(transfer) => println!(
                "{}: {} of {} downloaded",
                transfer.file,
                plan::size(transfer.bytes),
                plan::size(transfer.total_bytes)
            ),
            Update::Building => unreachable!("source files only"),
        }
        Ok(())
    })?;
    println!("The checked reference files are ready to send.");
    Ok(())
}

pub(crate) fn read(
    record: &Path,
    reference: &ReadsReferenceUsed,
    name: &str,
    offset: u64,
) -> Result<ReadsReferenceChunk> {
    let current = super::root(record)?;
    let pins = super::local_pins(&current, reference)?;
    let file = file(&pins, name)?;
    ensure!(
        offset < file.bytes,
        "The requested offset is past the end of the reference file."
    );
    let open = |pins: &SourceReceipt| -> Option<File> {
        let folder = source_folder(pins).ok()?;
        let path = folder.join(&file.name);
        if !managed(&folder) || super::file_size(&path)? != file.bytes {
            return None;
        }
        OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW)
            .open(path)
            .ok()
    };
    let input = open(&pins).or_else(|| {
        super::all_roots(record)
            .ok()?
            .into_iter()
            .filter(|root| root != &current)
            .find_map(|root| open(&super::local_pins(&root, reference).ok()?))
    });
    let input = input.context("Download the reference on this device before sending it.")?;
    read_chunk(input, file.bytes, offset)
}

fn read_chunk(mut input: impl Read + Seek, bytes: u64, offset: u64) -> Result<ReadsReferenceChunk> {
    input.seek(SeekFrom::Start(offset))?;
    let mut bytes = vec![0; (bytes - offset).min(READS_SEND_CHUNK) as usize];
    input.read_exact(&mut bytes)?;
    Ok(ReadsReferenceChunk {
        offset,
        data: STANDARD.encode(bytes),
    })
}

#[cfg(test)]
#[path = "transfer_tests.rs"]
mod tests;

pub(crate) fn receive(
    record: &Path,
    project: &Path,
    reference: &ReadsReferenceUsed,
    name: &str,
    chunk: ReadsReferenceChunk,
) -> Result<ReadsReferenceSendFile> {
    let _project = run::try_project_lock(project)
        .context("Stop the count on this device before sending its reference files.")?;
    let pins = receiver(record, project)?;
    ensure!(
        pins.reference == *reference,
        "The count now uses a different reference. Review the files to send again."
    );
    receive_pinned(&pins, name, chunk, super::check_disk)
}

fn receive_pinned(
    pins: &SourceReceipt,
    name: &str,
    chunk: ReadsReferenceChunk,
    check_space: impl FnOnce(&Path, &ReadsReferenceUsed, u64) -> Result<()>,
) -> Result<ReadsReferenceSendFile> {
    let file = file(pins, name)?;
    ensure!(
        chunk.data.len() as u64 <= READS_SEND_CHUNK.div_ceil(3) * 4,
        "The reference chunk is too large."
    );
    let data = STANDARD
        .decode(&chunk.data)
        .context("The reference chunk was damaged in transit.")?;
    ensure!(
        !data.is_empty() && data.len() as u64 <= READS_SEND_CHUNK,
        "The reference chunk is empty or too large."
    );
    let end = chunk
        .offset
        .checked_add(data.len() as u64)
        .filter(|end| *end <= file.bytes)
        .context("The reference chunk goes past the pinned file size.")?;
    let (release, _) = super::parts(&pins.reference)?;
    super::make_release(release)?;
    let _building = super::release_lock(release, false)
        .context("Another job is preparing this reference. Try sending again when it finishes.")?;
    super::note_sources(release, pins)?;
    let folder = source_folder(pins)?;
    publish_complete_partial(&folder, file)?;
    let mut info = state(&folder, file)?;
    if info.ready {
        return Ok(info);
    }
    ensure!(
        chunk.offset <= info.received,
        "The server has received {} bytes of {name}. Start sending again from that point.",
        info.received
    );
    if chunk.offset == info.received {
        check_space(release, &pins.reference, file.bytes - info.received)?;
    }
    let partial = partial(&folder, file);
    let mut output = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&partial)?;
    if chunk.offset < info.received {
        // A connection can drop after we commit a chunk but before its reply.
        ensure!(
            end <= info.received,
            "The server has received {} bytes of {name}. Start sending again from that point.",
            info.received
        );
        let mut saved = vec![0; data.len()];
        output.seek(SeekFrom::Start(chunk.offset))?;
        output.read_exact(&mut saved)?;
        ensure!(
            saved == data,
            "This chunk differs from what the server already received. Download the checked files again before sending."
        );
        return Ok(info);
    }
    output.set_len(info.received)?;
    output.seek(SeekFrom::Start(info.received))?;
    if let Err(error) = output.write_all(&data).and_then(|()| output.sync_data()) {
        output.set_len(info.received)?;
        return Err(error).context(
            "Couldn't write to the reference folder. Check the disk space and try sending again.",
        );
    }
    info.received = end;
    if end == file.bytes {
        drop(output);
        ensure!(
            publish_complete_partial(&folder, file)?,
            "{name} doesn't match its checksum. Download the checked files again and send this file from the beginning."
        );
        info.ready = true;
    }
    Ok(info)
}

fn publish_complete_partial(folder: &Path, file: &ReadsReferenceFile) -> Result<bool> {
    let staged = partial(folder, file);
    if super::file_size(&staged) != Some(file.bytes) {
        return Ok(false);
    }
    if !super::check_download(&staged, file, &|| Ok(()))? {
        fs::remove_file(staged)?;
        return Ok(false);
    }
    fs::rename(staged, folder.join(&file.name))?;
    Ok(true)
}
