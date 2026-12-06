//! Carry the pinned sources over the existing daemon connection. A partial
//! file is private to the receiver until its length and checksum agree.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use sandhill_proto::{
    READS_SEND_CHUNK, ReadsBarcodeList, ReadsIndex, ReadsKit, ReadsReferenceChunk,
    ReadsReferenceFetchPlan, ReadsReferenceFile, ReadsReferenceOrigin, ReadsReferenceSend,
    ReadsReferenceSendFile, ReadsReferenceUsed,
};
use serde::{Deserialize, Serialize};

use super::{SourceReceipt, Update, barcodes, pipeline};
use crate::quick::reads::{FileLock, plan, run};

#[derive(Deserialize, Serialize)]
pub(crate) struct Download {
    #[serde(flatten)]
    pub reference: ReadsReferenceUsed,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub barcode_kits: Vec<ReadsKit>,
    /// Omitted by older clients, which fetch all published source files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_files: Option<Vec<String>>,
}

struct Pins {
    /// The release's published files, noted in its receipt as they arrive.
    sources: SourceReceipt,
    /// The source files that may be sent: all of them, or for the full
    /// pipeline only its genome FASTA and GTF.
    sent: Vec<ReadsReferenceFile>,
    /// For the full pipeline's review rather than the quick count's.
    pipeline: bool,
    barcodes: Vec<ReadsBarcodeList>,
    barcode_files: Vec<ReadsReferenceFile>,
}

impl Pins {
    fn new(sources: SourceReceipt, barcodes: Vec<ReadsBarcodeList>) -> Self {
        Self {
            sent: sources.files.clone(),
            sources,
            pipeline: false,
            barcode_files: barcodes.iter().map(barcodes::reference_file).collect(),
            barcodes,
        }
    }

    /// The full pipeline's genome FASTA and GTF, in the release's order.
    fn pipeline(found: &pipeline::Sources) -> Self {
        let sources = SourceReceipt {
            reference: found.reference.reference.clone(),
            files: found.reference.files.clone(),
        };
        let sent = sources
            .files
            .iter()
            .filter(|file| [&found.genome.name, &found.annotation.name].contains(&&file.name))
            .cloned()
            .collect();
        Self {
            sent,
            pipeline: true,
            ..Self::new(sources, Vec::new())
        }
    }

    fn areas(&self) -> Result<[Area<'_>; 2]> {
        let (release, _) = super::parts(&self.sources.reference)?;
        let root = release
            .parent()
            .context("The reference folder has moved.")?;
        Ok([
            Area::Sources(release, self),
            Area::Barcodes(root, &self.barcode_files),
        ])
    }

    fn file(&self, name: &str) -> Result<(Area<'_>, &ReadsReferenceFile)> {
        self.areas()?
            .into_iter()
            .find_map(|area| {
                let file = area.files().iter().find(|file| file.name == name)?;
                Some((area, file))
            })
            .context("This file isn't part of the approved reference or barcode lists.")
    }

    fn kits(&self) -> Vec<ReadsKit> {
        self.barcodes.iter().map(|list| list.kit).collect()
    }
}

#[derive(Clone, Copy)]
enum Area<'a> {
    Sources(&'a Path, &'a Pins),
    Barcodes(&'a Path, &'a [ReadsReferenceFile]),
}

impl<'a> Area<'a> {
    fn files(self) -> &'a [ReadsReferenceFile] {
        match self {
            Self::Sources(_, pins) => &pins.sent,
            Self::Barcodes(_, files) => files,
        }
    }

    fn folder(self) -> PathBuf {
        match self {
            Self::Sources(release, _) => release.join("sources"),
            Self::Barcodes(root, _) => root.join("barcodes"),
        }
    }

    fn managed(self, folder: &Path) -> bool {
        let parent = match self {
            Self::Sources(release, _) => super::managed(release),
            Self::Barcodes(root, _) => root.canonicalize().is_ok_and(|path| path == root),
        };
        parent && fs::symlink_metadata(folder).is_ok_and(|info| info.is_dir())
    }

    fn lock(self, folder: &Path, create: bool) -> Result<(FileLock, Option<FileLock>)> {
        match self {
            Self::Sources(release, pins) => {
                if create {
                    super::make_release(release)?;
                }
                let lock = super::release_lock(release, false)?;
                // As the pipeline's own download: never over a kept
                // index's receipt.
                if create && !(pins.pipeline && pipeline::has_index(release)) {
                    super::note_sources(release, &pins.sources)?;
                }
                Ok((lock, None))
            }
            Self::Barcodes(root, _) => {
                if create {
                    fs::create_dir_all(root)?;
                    ensure!(
                        root.canonicalize()? == root,
                        "The reference folder points to another location."
                    );
                    run::plain_dir(folder)?;
                }
                let transfer = FileLock(super::open_lock(
                    &folder.join(".download.lock"),
                    false,
                    false,
                )?);
                let usage = FileLock(super::open_lock(&folder.join(".use.lock"), true, true)?);
                Ok((transfer, Some(usage)))
            }
        }
    }
}

fn receiver(record: &Path, project: &Path, pipeline: bool) -> Result<Pins> {
    if pipeline {
        return pipeline_receiver(record, project);
    }
    let plan = run::approved_plan(project)?
        .context("Review and start the count before sending its reference.")?;
    let reference = &plan.reference.reference;
    let (release, _) = super::parts(reference)?;
    let root = release
        .parent()
        .context("The reference folder has moved.")?;
    ensure!(
        super::all_roots(record)?
            .iter()
            .any(|folder| folder == root),
        "Choose the count's reference folder on this device before sending."
    );
    super::check_pins(root, reference, &plan.reference.files)?;
    let pins = local_sources(root, reference)?;
    ensure!(
        pins.reference == *reference,
        "The approved reference has changed. Review the count again."
    );
    let lists = barcodes::pins(plan.barcode_lists.iter().map(|list| list.kit));
    barcodes::check_pins(&lists, &plan.barcode_lists)?;
    Ok(Pins::new(pins, lists))
}

/// The full pipeline's approved genome and GTF, checked as Continue will
/// check them. Your own files are copied on the server, never sent.
fn pipeline_receiver(record: &Path, project: &Path) -> Result<Pins> {
    let work = crate::quick::reads::pipeline::work(project)
        .context("Review the full pipeline before sending its reference.")?;
    let analysis = crate::quick::guided::read(project)?;
    let found = crate::quick::reads::pipeline::plan::reviewed_sources(
        &analysis,
        record,
        &work.plan.reference,
    )?;
    ensure!(
        !matches!(
            found.reference.reference.origin,
            ReadsReferenceOrigin::Files { .. }
        ),
        "These are your own reference files. Choose the files on the device that will count the reads."
    );
    let pins = Pins::pipeline(&found);
    ensure!(
        pins.sent.len() == 2,
        "The reference has changed since the review. Review the full pipeline again."
    );
    Ok(pins)
}

fn local_sources(root: &Path, reference: &ReadsReferenceUsed) -> Result<SourceReceipt> {
    let ReadsReferenceOrigin::Files { fingerprint, .. } = &reference.origin else {
        return super::local_pins(root, reference);
    };
    ensure!(
        reference.index == ReadsIndex::SingleCell
            && reference.salmon_version == super::super::tools::index_version(reference.index)
            && fingerprint.len() == 64
            && fingerprint.bytes().all(|b| b.is_ascii_hexdigit()),
        "Choose your own reference files on the device that will count the reads."
    );
    // A custom reference's barcode lists can be sent. Its files stay on
    // the device where the user chose them.
    let local = super::from_files(
        root,
        reference.origin.clone(),
        reference.index,
        &reference.salmon_version,
    );
    let mut remote = reference.clone();
    remote.folder.clone_from(&local.folder);
    ensure!(remote == local, "The reference details have changed.");
    Ok(SourceReceipt {
        reference: local,
        files: Vec::new(),
    })
}

fn local_pins(root: &Path, download: &Download) -> Result<Pins> {
    let sources = local_sources(root, &download.reference)?;
    ensure!(
        download.barcode_kits.is_empty() || sources.reference.index == ReadsIndex::SingleCell,
        "Barcode lists belong to a single-cell count."
    );
    if let Some(names) = &download.source_files {
        ensure!(
            names
                .iter()
                .all(|name| sources.files.iter().any(|file| file.name == *name)),
            "A requested source file isn't part of the published reference."
        );
    }
    Ok(Pins::new(
        sources,
        barcodes::pins(download.barcode_kits.iter().copied()),
    ))
}

pub(super) fn partial(folder: &Path, file: &ReadsReferenceFile) -> PathBuf {
    folder.join(format!(".{}.send-part", file.name))
}

fn state(
    area: Area<'_>,
    folder: &Path,
    file: &ReadsReferenceFile,
) -> Result<ReadsReferenceSendFile> {
    let managed = area.managed(folder);
    let ready = managed && super::check_download(&folder.join(&file.name), file, &|| Ok(()))?;
    let received = if ready {
        file.bytes
    } else if managed {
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

pub(crate) fn review(record: &Path, project: &Path, pipeline: bool) -> Result<ReadsReferenceSend> {
    review_pinned(&receiver(record, project, pipeline)?)
}

fn review_pinned(pins: &Pins) -> Result<ReadsReferenceSend> {
    let mut files = Vec::new();
    for area in pins.areas()? {
        let folder = area.folder();
        if area.managed(&folder)
            && area
                .files()
                .iter()
                .any(|file| super::file_size(&partial(&folder, file)) == Some(file.bytes))
            && let Ok(_lease) = area.lock(&folder, false)
        {
            for file in area.files() {
                publish_complete_partial(&folder, file)?;
            }
        }
        for file in area.files() {
            files.push(state(area, &folder, file)?);
        }
    }
    let needed = files.iter().map(|f| f.bytes - f.received).sum();
    let (release, _) = super::parts(&pins.sources.reference)?;
    let space = plan::disk_space(release, super::purpose(&pins.sources.reference), needed)?;
    Ok(ReadsReferenceSend {
        files,
        barcode_kits: pins.kits(),
        reference: pins.sources.reference.clone(),
        space,
        pipeline: pins.pipeline,
    })
}

pub(crate) fn plan_fetch(record: &Path, download: &Download) -> Result<ReadsReferenceFetchPlan> {
    let root = super::root(record)?;
    let pins = local_pins(&root, download)?;
    let mut files = Vec::new();
    for area in pins.areas()? {
        let folder = area.folder();
        for pin in area.files() {
            if matches!(area, Area::Sources(..))
                && download
                    .source_files
                    .as_ref()
                    .is_some_and(|names| !names.contains(&pin.name))
            {
                continue;
            }
            let mut file = pin.clone();
            file.ready = state(area, &folder, pin)?.ready;
            files.push(file);
        }
    }
    let download_bytes = files
        .iter()
        .filter(|file| !file.ready)
        .map(|file| file.bytes)
        .sum();
    let space = plan::disk_space(
        &root,
        super::purpose(&pins.sources.reference),
        download_bytes,
    )?;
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
        barcode_kits: pins.kits(),
        reference: pins.sources.reference,
        files,
        download_bytes,
        space,
        problems,
    })
}

/// The Mac's download job. Its log keeps every cause of a failure; its
/// last line is one sentence, which the card shows.
pub(crate) fn fetch(record: &Path, download: &Download) -> Result<()> {
    fetch_checked(record, download).map_err(|error| {
        eprintln!("{error:?}");
        anyhow::Error::msg(super::download_sentence(&error))
    })
}

fn fetch_checked(record: &Path, download: &Download) -> Result<()> {
    let root = super::root(record)?;
    let pins = local_pins(&root, download)?;
    ensure!(
        pins.sources.reference == download.reference,
        "The reference folder changed. Review the Mac download again."
    );
    let report = |transfer: sandhill_proto::ReadsTransfer| {
        println!(
            "{}: {} of {} downloaded",
            transfer.file,
            plan::size(transfer.bytes),
            plan::size(transfer.total_bytes)
        );
        Ok(())
    };
    if download
        .source_files
        .as_ref()
        .map_or(!pins.sources.files.is_empty(), |names| !names.is_empty())
    {
        super::fetch_sources(
            pins.sources,
            download.source_files.as_deref(),
            &mut |update| match update {
                Update::Waiting => {
                    println!("Checking the published reference files.");
                    Ok(())
                }
                Update::Download(transfer) => report(transfer),
                Update::Building => unreachable!("source files only"),
            },
        )?;
    }
    if !pins.barcodes.is_empty() {
        fs::create_dir_all(&root)?;
        let _usage = barcodes::prepare(&root, &pins.barcodes, &|| Ok(()), report)?;
    }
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
    let kits = if reference.index == ReadsIndex::SingleCell {
        ReadsKit::ALL.as_slice()
    } else {
        &[]
    };
    let lists = barcodes::pins(kits.iter().copied());
    let pins = Pins::new(local_sources(&current, reference)?, lists.clone());
    let (_, file) = pins.file(name)?;
    ensure!(
        offset < file.bytes,
        "The requested offset is past the end of the reference file."
    );
    let open = |pins: &Pins| -> Option<File> {
        let (area, _) = pins.file(name).ok()?;
        let folder = area.folder();
        let path = folder.join(&file.name);
        if !area.managed(&folder) || super::file_size(&path)? != file.bytes {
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
            .find_map(|root| {
                open(&Pins::new(
                    local_sources(&root, reference).ok()?,
                    lists.clone(),
                ))
            })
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
    pipeline: bool,
) -> Result<ReadsReferenceSendFile> {
    // The analysis's lock for the count or the pipeline, held while a
    // part is written.
    let (_count, _pipeline) = if pipeline {
        let lock = crate::quick::reads::pipeline::try_lock(project)
            .context("Stop the pipeline on this server before sending its reference files.")?;
        (None, Some(lock))
    } else {
        let lock = run::try_project_lock(project)
            .context("Stop the count on this device before sending its reference files.")?;
        (Some(lock), None)
    };
    let pins = receiver(record, project, pipeline)?;
    ensure!(
        pins.sources.reference == *reference,
        "The {} now uses a different reference. Review the files to send again.",
        if pipeline { "full pipeline" } else { "count" }
    );
    receive_pinned(&pins, name, chunk, super::check_disk)
}

fn receive_pinned(
    pins: &Pins,
    name: &str,
    chunk: ReadsReferenceChunk,
    check_space: impl FnOnce(&Path, &ReadsReferenceUsed, u64) -> Result<()>,
) -> Result<ReadsReferenceSendFile> {
    let (area, file) = pins.file(name)?;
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
    let folder = area.folder();
    let _building = area
        .lock(&folder, true)
        .context("Another job is preparing this reference. Try sending again when it finishes.")?;
    publish_complete_partial(&folder, file)?;
    let mut info = state(area, &folder, file)?;
    if info.ready {
        return Ok(info);
    }
    ensure!(
        chunk.offset <= info.received,
        "The server has received {} bytes of {name}. Start sending again from that point.",
        info.received
    );
    if chunk.offset == info.received {
        check_space(&folder, &pins.sources.reference, file.bytes - info.received)?;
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
