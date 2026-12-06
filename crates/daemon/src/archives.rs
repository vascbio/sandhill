//! Archives for the file tree, as Finder's Compress and Archive Utility do
//! it. Packing a file or folder beside itself: a `.zip`; gzip (`.gz` for a
//! file, `.tar.gz` for a folder, since gzip holds one file); or bgzip, the
//! blocked `.gz` that tabix and samtools index. Unpacking `.zip`,
//! `.tar.gz`/`.tgz` and `.gz`/`.bgz` (plain or bgzip) beside the archive:
//! a single item comes out as itself, several go into a folder named after
//! the archive. The original always stays and nothing is replaced: a taken
//! name is numbered ("results 2"). Links inside folders stay links.
//!
//! Work started with a task id reports how many input bytes it has read
//! ([`progress`]) and stops when asked ([`cancel`]), leaving nothing half
//! made.

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufReader, BufWriter, ErrorKind, Read, Seek, SeekFrom, Write};
use std::num::NonZero;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

use anyhow::{Context, Result, bail};
use flate2::read::MultiGzDecoder;
use flate2::{Compression, GzBuilder};
use noodles_bgzf as bgzf;
use sandhill_proto::{ArchiveFormat, ArchiveProgress, CANCELLED_ERROR, FileWritten};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipArchive, ZipWriter};

use crate::fileops::written;
use crate::files::{resolve, temporary_file};
use crate::paths::rename_exclusive;

/// Big buffers: archives of sequencing data run to gigabytes.
const BUFFER: usize = 1 << 20;
/// Zip entries this big need zip64 sizes.
const ZIP64_AT: u64 = u32::MAX as u64;
/// The most threads bgzip compresses with: servers are shared.
const BGZIP_THREADS: usize = 8;
/// What a Mac adds to the zips it makes; not part of the data.
const MAC_EXTRAS: &str = "__MACOSX";
/// How many numbered names are tried before giving up.
const NAMES: u32 = 10_000;

/// How far one compression or extraction is, and whether to stop it.
#[derive(Default)]
struct Progress {
    done: AtomicU64,
    total: AtomicU64,
    cancelled: AtomicBool,
    published: Mutex<bool>,
}

impl Progress {
    fn check(&self) -> io::Result<()> {
        if self.cancelled.load(Ordering::Relaxed) {
            return Err(io::Error::other(format!("{CANCELLED_ERROR} stopped")));
        }
        Ok(())
    }

    fn publish_archive(&self, from: &Path, to: &Path) -> io::Result<()> {
        // The rename and a Cancel must agree on which happened first.
        let mut published = self.published.lock().unwrap();
        self.check()?;
        rename_exclusive(from, to)?;
        *published = true;
        Ok(())
    }

    fn cancel(&self) -> bool {
        let published = self.published.lock().unwrap();
        if *published {
            return false;
        }
        self.cancelled.store(true, Ordering::Relaxed);
        true
    }
}

/// The work under way that the app named, by its task id.
static TASKS: LazyLock<Mutex<HashMap<String, Arc<Progress>>>> = LazyLock::new(Default::default);

/// A task's progress, listed under its id until dropped.
struct Task {
    id: Option<String>,
    progress: Arc<Progress>,
}

impl Task {
    fn start(id: Option<String>) -> Self {
        let progress = Arc::new(Progress::default());
        if let Some(id) = &id {
            TASKS.lock().unwrap().insert(id.clone(), progress.clone());
        }
        Task { id, progress }
    }

    /// The error as the caller sees it: plain "cancelled" when it was
    /// stopped, so the app needn't show it as a failure.
    fn outcome<T>(&self, result: Result<T>, what: &str) -> Result<T> {
        if self.progress.cancelled.load(Ordering::Relaxed) {
            bail!("{CANCELLED_ERROR} {what} stopped");
        }
        result.with_context(|| what.to_string())
    }
}

impl Drop for Task {
    fn drop(&mut self) {
        if let Some(id) = &self.id {
            TASKS.lock().unwrap().remove(id);
        }
    }
}

/// How far the task `id` is; none once it has finished.
pub fn progress(id: &str) -> Option<ArchiveProgress> {
    let tasks = TASKS.lock().unwrap();
    let p = tasks.get(id)?;
    let total = p.total.load(Ordering::Relaxed);
    Some(ArchiveProgress {
        done: p.done.load(Ordering::Relaxed).min(total),
        total,
    })
}

/// Asks the task `id` to stop. A compression that has published its archive
/// is complete even if its reply has yet to reach the app.
pub fn cancel(id: &str) -> bool {
    let task = TASKS.lock().unwrap().get(id).cloned();
    task.is_some_and(|p| p.cancel())
}

/// A reader that counts what it reads into the task's progress and fails
/// once the task is cancelled.
struct Counted<R> {
    inner: R,
    progress: Arc<Progress>,
}

impl<R: Read> Read for Counted<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.progress.check()?;
        let n = self.inner.read(buf)?;
        self.progress.done.fetch_add(n as u64, Ordering::Relaxed);
        Ok(n)
    }
}

impl<R: Seek> Seek for Counted<R> {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        self.inner.seek(pos)
    }
}

fn counted(path: &Path, progress: &Arc<Progress>) -> io::Result<BufReader<Counted<File>>> {
    Ok(BufReader::with_capacity(
        BUFFER,
        Counted {
            inner: File::open(path)?,
            progress: progress.clone(),
        },
    ))
}

pub fn compress(path: &str, format: ArchiveFormat, task: Option<String>) -> Result<FileWritten> {
    let task = Task::start(task);
    let path = resolve(path)?;
    // The item itself is followed if it's a link; links inside a folder aren't.
    let meta = fs::metadata(&path).with_context(|| format!("cannot find {}", path.display()))?;
    let (Some(name), Some(dir)) = (path.file_name(), path.parent()) else {
        bail!("cannot compress {}", path.display());
    };
    let name = name.to_string_lossy().into_owned();
    let ext = match (format, meta.is_dir()) {
        (ArchiveFormat::Zip, _) => ".zip",
        (ArchiveFormat::Gzip | ArchiveFormat::Bgzip, false) => ".gz",
        (ArchiveFormat::Gzip, true) => ".tar.gz",
        (ArchiveFormat::Bgzip, true) => {
            bail!("bgzip packs one file; compress the folder to .tar.gz instead")
        }
    };
    let total = if meta.is_dir() {
        files_size(&path)
    } else {
        meta.len()
    };
    task.progress.total.store(total, Ordering::Relaxed);
    let progress = &task.progress;
    let packed = pack_into(dir, &name, ext, progress, |out| {
        match (format, meta.is_dir()) {
            (ArchiveFormat::Zip, _) => write_zip(&path, &name, &meta, out, progress),
            (ArchiveFormat::Gzip, false) => write_gzip(&path, &name, &meta, out, progress),
            (ArchiveFormat::Gzip, true) => write_tar_gz(&path, &name, out, progress),
            (ArchiveFormat::Bgzip, _) => write_bgzip(&path, out, progress),
        }
    });
    let target = task.outcome(packed, &format!("cannot compress {}", path.display()))?;
    written(&target)
}

fn pack_into(
    dir: &Path,
    name: &str,
    ext: &str,
    progress: &Progress,
    pack: impl FnOnce(BufWriter<File>) -> Result<()>,
) -> Result<PathBuf> {
    let mut temp =
        temporary_file(dir).with_context(|| format!("cannot write in {}", dir.display()))?;
    pack(BufWriter::with_capacity(
        BUFFER,
        temp.as_file().try_clone()?,
    ))?;
    let (target, ()) = claim_free(
        dir,
        |n| format!("{}{ext}", numbered(name, n, true)),
        |to| progress.publish_archive(temp.path(), to),
    )?;
    temp.disable_cleanup(true);
    Ok(target)
}

/// Unpacks an archive beside itself. Returns what came out: the one file
/// or folder inside, or the folder holding several.
pub fn extract(path: &str, task: Option<String>) -> Result<FileWritten> {
    let task = Task::start(task);
    let path = resolve(path)?;
    let (Some(name), Some(dir)) = (path.file_name(), path.parent()) else {
        bail!("cannot extract {}", path.display());
    };
    let name = name.to_string_lossy().into_owned();
    let Some((kind, stem)) = archive_kind(&name) else {
        bail!("{name} is not a .zip, .tar.gz, .tgz, .gz or .bgz file");
    };
    let size = fs::metadata(&path)
        .with_context(|| format!("cannot find {}", path.display()))?
        .len();
    task.progress.total.store(size, Ordering::Relaxed);
    let out = match kind {
        Kind::Gzip => decompress(&path, dir, stem, &task.progress),
        Kind::Zip | Kind::TarGz => unpack(&path, dir, &name, stem, kind, &task.progress),
    };
    let out = task.outcome(out, &format!("cannot extract {}", path.display()))?;
    written(&out)
}

/// The bytes of the files under `dir`, not following links.
fn files_size(dir: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .map(|entry| match entry.metadata() {
            Ok(meta) if meta.is_dir() => files_size(&entry.path()),
            Ok(meta) if meta.is_file() => meta.len(),
            _ => 0,
        })
        .sum()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Zip,
    TarGz,
    /// One file, plain gzip or bgzip.
    Gzip,
}

/// What an archive is, by its name, and its name without the extension.
fn archive_kind(name: &str) -> Option<(Kind, &str)> {
    let lower = name.to_ascii_lowercase();
    [
        (".tar.gz", Kind::TarGz),
        (".tgz", Kind::TarGz),
        (".zip", Kind::Zip),
        (".gz", Kind::Gzip),
        (".bgz", Kind::Gzip),
    ]
    .into_iter()
    .find(|(ext, _)| lower.len() > ext.len() && lower.ends_with(ext))
    // The extension is ASCII, so cutting its length off keeps whole letters.
    .map(|(ext, kind)| (kind, &name[..name.len() - ext.len()]))
}

/// A gzip or bgzip file's one file, written beside it.
fn decompress(path: &Path, dir: &Path, stem: &str, progress: &Arc<Progress>) -> Result<PathBuf> {
    let (target, file) = create_free(dir, |n| numbered(stem, n, false))?;
    let copied = (|| {
        let mut input = MultiGzDecoder::new(counted(path, progress)?);
        let mut out = BufWriter::with_capacity(BUFFER, file);
        io::copy(&mut input, &mut out)?;
        finish(out)
    })();
    if let Err(err) = copied {
        let _ = fs::remove_file(&target);
        return Err(err);
    }
    Ok(target)
}

/// A zip's or tarball's contents, unpacked into a hidden folder first so
/// nothing half-done shows, then moved beside the archive.
fn unpack(
    path: &Path,
    dir: &Path,
    name: &str,
    stem: &str,
    kind: Kind,
    progress: &Arc<Progress>,
) -> Result<PathBuf> {
    let staging = make_staging(dir, name)?;
    let unpacked = (|| {
        let input = counted(path, progress)?;
        // Both refuse entries that would land outside the folder.
        if kind == Kind::Zip {
            ZipArchive::new(input)?.extract(&staging)?;
        } else {
            unpack_tar(MultiGzDecoder::new(input), &staging)?;
        }
        progress.check()?;
        if fs::symlink_metadata(staging.join(MAC_EXTRAS)).is_ok() {
            fs::remove_dir_all(staging.join(MAC_EXTRAS))?;
        }
        let items: Vec<_> = fs::read_dir(&staging)?.collect::<io::Result<_>>()?;
        if let [item] = &items[..] {
            let is_dir = item.file_type()?.is_dir();
            let name = item.file_name();
            let to = move_free(&item.path(), dir, |n| {
                numbered(&name.to_string_lossy(), n, is_dir)
            })?;
            fs::remove_dir(&staging)?;
            Ok(to)
        } else {
            move_free(&staging, dir, |n| numbered(stem, n, true))
        }
    })();
    if unpacked.is_err() {
        let _ = fs::remove_dir_all(&staging);
    }
    unpacked
}

fn unpack_tar(input: impl Read, staging: &Path) -> Result<()> {
    let staging = staging.canonicalize()?;
    let mut archive = tar::Archive::new(input);
    let mut directories = Vec::new();
    let unpack_entry = |mut entry: tar::Entry<'_, _>| -> Result<()> {
        // tar's unpack_in strips absolute roots and returns false for '..'.
        if entry.path()?.is_absolute() || !entry.unpack_in(&staging)? {
            bail!(
                "archive entry {} reaches outside the folder",
                entry.path()?.display()
            );
        }
        Ok(())
    };
    for entry in archive.entries()? {
        let entry = entry?;
        if entry.header().entry_type().is_dir() {
            directories.push(entry);
        } else {
            unpack_entry(entry)?;
        }
    }
    // Apply directory permissions after their contents, deepest paths first.
    directories.sort_by(|a, b| b.path_bytes().cmp(&a.path_bytes()));
    for entry in directories {
        unpack_entry(entry)?;
    }
    Ok(())
}

/// ".name.extracting", made new so two extractions never share one.
fn make_staging(dir: &Path, name: &str) -> Result<PathBuf> {
    for n in 1..NAMES {
        let staging = dir.join(numbered(&format!(".{name}.extracting"), n, true));
        match fs::create_dir(&staging) {
            Ok(()) => return Ok(staging),
            Err(err) if err.kind() == ErrorKind::AlreadyExists => continue,
            Err(err) => {
                return Err(err).with_context(|| format!("cannot make {}", staging.display()));
            }
        }
    }
    bail!("no free folder to extract {name} into")
}

/// The first name free in both a scratch session and its kept copy.
pub(crate) fn free_path_in(
    dir: &Path,
    mirror: Option<&Path>,
    name: &str,
    is_dir: bool,
) -> Result<PathBuf> {
    (1..NAMES)
        .map(|n| numbered(name, n, is_dir))
        .find_map(|name| {
            let path = dir.join(&name);
            (missing(&path) && mirror.is_none_or(|m| missing(&m.join(&name)))).then_some(path)
        })
        .with_context(|| format!("no free name for {name} in {}", dir.display()))
}

fn missing(path: &Path) -> bool {
    matches!(fs::symlink_metadata(path), Err(err) if err.kind() == ErrorKind::NotFound)
}

pub(crate) fn create_new(path: &Path) -> io::Result<File> {
    OpenOptions::new().write(true).create_new(true).open(path)
}

/// A new file at the first free name `name_for(1)`, `name_for(2)`…, made
/// only if nothing is there, so two at once never write into one file.
fn create_free(dir: &Path, name_for: impl Fn(u32) -> String) -> Result<(PathBuf, File)> {
    claim_free(dir, name_for, create_new)
}

/// Move a finished item to the first name still free at the moment of the move.
fn move_free(from: &Path, dir: &Path, name_for: impl Fn(u32) -> String) -> Result<PathBuf> {
    claim_free(dir, name_for, |to| rename_exclusive(from, to)).map(|(path, ())| path)
}

fn claim_free<T>(
    dir: &Path,
    name_for: impl Fn(u32) -> String,
    claim: impl Fn(&Path) -> io::Result<T>,
) -> Result<(PathBuf, T)> {
    for n in 1..NAMES {
        let candidate = dir.join(name_for(n));
        match claim(&candidate) {
            Ok(item) => return Ok((candidate, item)),
            Err(err) if err.kind() == ErrorKind::AlreadyExists => continue,
            Err(err) => {
                return Err(err).with_context(|| format!("cannot write {}", candidate.display()));
            }
        }
    }
    bail!("no free name for {} in {}", name_for(1), dir.display())
}

/// "name", then as Finder numbers: "name 2" for a whole name (a folder),
/// "reads 2.fastq" for a file.
fn numbered(name: &str, n: u32, whole: bool) -> String {
    if n == 1 {
        return name.to_string();
    }
    let dot = sandhill_proto::quick_table_stem(name)
        .map(str::len)
        .or_else(|| name.rfind('.'));
    match dot.filter(|&dot| dot > 0 && !whole) {
        Some(dot) => format!("{} {n}{}", &name[..dot], &name[dot..]),
        None => format!("{name} {n}"),
    }
}

fn write_gzip(
    path: &Path,
    name: &str,
    meta: &fs::Metadata,
    out: BufWriter<File>,
    progress: &Arc<Progress>,
) -> Result<()> {
    let mut gz = GzBuilder::new()
        .filename(name.as_bytes())
        .mtime(u32::try_from(meta.mtime()).unwrap_or(0))
        .write(out, Compression::default());
    io::copy(&mut counted(path, progress)?, &mut gz)?;
    finish(gz.finish()?)
}

/// BGZF blocks, compressed on several threads, ending with bgzip's empty
/// end-of-file block.
fn write_bgzip(path: &Path, out: BufWriter<File>, progress: &Arc<Progress>) -> Result<()> {
    let threads = std::thread::available_parallelism()
        .map_or(1, NonZero::get)
        .min(BGZIP_THREADS);
    let mut writer = bgzf::io::MultithreadedWriter::with_worker_count(
        NonZero::new(threads).unwrap_or(NonZero::<usize>::MIN),
        out,
    );
    let copied = io::copy(&mut counted(path, progress)?, &mut writer);
    // Finished either way, so its threads end.
    let out = writer.finish()?;
    copied?;
    finish(out)
}

fn write_tar_gz(
    path: &Path,
    name: &str,
    out: BufWriter<File>,
    progress: &Arc<Progress>,
) -> Result<()> {
    let gz = GzBuilder::new().write(out, Compression::default());
    let mut tar = tar::Builder::new(gz);
    tar.follow_symlinks(false);
    add_to_tar(&mut tar, path, name, progress)?;
    finish(tar.into_inner()?.finish()?)
}

/// Adds a file, link or folder (and everything in it) under `entry`,
/// reading files through the task's count.
fn add_to_tar<W: Write>(
    tar: &mut tar::Builder<W>,
    path: &Path,
    entry: &str,
    progress: &Arc<Progress>,
) -> Result<()> {
    progress.check()?;
    let meta = fs::symlink_metadata(path)?;
    if meta.is_file() {
        let mut header = tar::Header::new_gnu();
        header.set_metadata(&meta);
        tar.append_data(&mut header, entry, counted(path, progress)?)?;
    } else if meta.is_dir() {
        tar.append_dir(entry, path)?;
        let mut children: Vec<_> = fs::read_dir(path)?.collect::<io::Result<_>>()?;
        children.sort_by_key(|c| c.file_name());
        for child in children {
            let child_entry = format!("{entry}/{}", child.file_name().to_string_lossy());
            add_to_tar(tar, &child.path(), &child_entry, progress)?;
        }
    } else {
        // Links and the like, as they are.
        tar.append_path_with_name(path, entry)?;
    }
    Ok(())
}

fn write_zip(
    path: &Path,
    name: &str,
    meta: &fs::Metadata,
    out: BufWriter<File>,
    progress: &Arc<Progress>,
) -> Result<()> {
    let mut zip = ZipWriter::new(out);
    add_to_zip(&mut zip, path, name, meta, progress)?;
    finish(zip.finish()?)
}

/// Adds a file, link or folder (and everything in it) under `entry`.
fn add_to_zip(
    zip: &mut ZipWriter<BufWriter<File>>,
    path: &Path,
    entry: &str,
    meta: &fs::Metadata,
    progress: &Arc<Progress>,
) -> Result<()> {
    progress.check()?;
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .unix_permissions(meta.mode() & 0o7777)
        .last_modified_time(zip_time(meta.mtime()));
    if meta.file_type().is_symlink() {
        let target = fs::read_link(path)?;
        zip.add_symlink(entry, target.to_string_lossy(), options)?;
    } else if meta.is_dir() {
        zip.add_directory(format!("{entry}/"), options)?;
        let mut children: Vec<_> = fs::read_dir(path)?.collect::<io::Result<_>>()?;
        children.sort_by_key(|c| c.file_name());
        for child in children {
            let child_meta = fs::symlink_metadata(child.path())?;
            let child_entry = format!("{entry}/{}", child.file_name().to_string_lossy());
            add_to_zip(zip, &child.path(), &child_entry, &child_meta, progress)?;
        }
    } else {
        zip.start_file(entry, options.large_file(meta.len() >= ZIP64_AT))?;
        io::copy(&mut counted(path, progress)?, zip)?;
    }
    Ok(())
}

/// A file's modification time as zip stores it: local time, from 1980.
fn zip_time(mtime: i64) -> DateTime {
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    // The type `localtime_r` takes, without naming `libc::time_t` (deprecated
    // on musl, which is changing its width).
    let time = mtime as _;
    // SAFETY: both pointers are valid for the call; localtime_r is the
    // thread-safe form.
    if unsafe { libc::localtime_r(&time, &mut tm) }.is_null() {
        return DateTime::default();
    }
    DateTime::from_date_and_time(
        u16::try_from(tm.tm_year + 1900).unwrap_or(1980),
        tm.tm_mon as u8 + 1,
        tm.tm_mday as u8,
        tm.tm_hour as u8,
        tm.tm_min as u8,
        tm.tm_sec.min(59) as u8,
    )
    .unwrap_or_default()
}

/// Writes out what's buffered and makes sure it reached the disk.
fn finish(mut out: BufWriter<File>) -> Result<()> {
    out.flush()?;
    out.get_ref().sync_all()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quick::test_common as common;

    #[test]
    fn archives_are_known_by_their_whole_extension() {
        assert_eq!(
            archive_kind("results.tar.gz"),
            Some((Kind::TarGz, "results"))
        );
        assert_eq!(archive_kind("Results.TGZ"), Some((Kind::TarGz, "Results")));
        assert_eq!(
            archive_kind("reads.fastq.gz"),
            Some((Kind::Gzip, "reads.fastq"))
        );
        assert_eq!(
            archive_kind("calls.vcf.bgz"),
            Some((Kind::Gzip, "calls.vcf"))
        );
        assert_eq!(archive_kind("data.csv.zip"), Some((Kind::Zip, "data.csv")));
        assert_eq!(archive_kind(".gz"), None);
        assert_eq!(archive_kind("notes.txt"), None);
    }

    #[test]
    fn a_tar_entry_outside_refuses_the_whole_extraction() {
        let dir = common::tempdir().unwrap();
        let archive = dir.path().join("results.tar.gz");
        let mut tar = tar::Builder::new(
            GzBuilder::new().write(File::create(&archive).unwrap(), Compression::fast()),
        );
        for (name, data) in [
            ("TP53.tsv", &b"TP53\t1\n"[..]),
            ("../GAPDH.tsv", &b"GAPDH\t2\n"[..]),
        ] {
            let mut header = tar::Header::new_gnu();
            header.set_size(data.len() as u64);
            header.set_mode(0o644);
            // Set the raw name as supplied by the archive. The usual
            // builder rejects a parent-directory component.
            header.as_mut_bytes()[..name.len()].copy_from_slice(name.as_bytes());
            header.set_cksum();
            tar.append(&header, data).unwrap();
        }
        tar.into_inner().unwrap().finish().unwrap();

        let err = extract(archive.to_str().unwrap(), None).unwrap_err();
        assert!(format!("{err:#}").contains("../GAPDH.tsv"), "{err:#}");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn another_extraction_can_claim_the_name_before_the_move() {
        let dir = common::tempdir().unwrap();
        let staged = dir.path().join("staged-GAPDH.tsv");
        fs::write(&staged, b"GAPDH\t2\n").unwrap();
        let picked = free_path_in(dir.path(), None, "GAPDH.tsv", false).unwrap();
        // The other extraction finishes between picking the name and moving.
        fs::write(&picked, b"GAPDH\t1\n").unwrap();

        let moved = rename_exclusive(&staged, &picked);
        assert_eq!(fs::read(&picked).unwrap(), b"GAPDH\t1\n");
        assert_eq!(moved.unwrap_err().kind(), ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&staged).unwrap(), b"GAPDH\t2\n");
        let moved = move_free(&staged, dir.path(), |n| numbered("GAPDH.tsv", n, false)).unwrap();
        assert_eq!(moved, dir.path().join("GAPDH 2.tsv"));
        assert_eq!(fs::read(&moved).unwrap(), b"GAPDH\t2\n");
    }

    #[test]
    fn only_a_finished_archive_gets_the_final_name() {
        let dir = common::tempdir().unwrap();
        let target = dir.path().join("results.zip");
        let stopped = pack_into(
            dir.path(),
            "results",
            ".zip",
            &Progress::default(),
            |mut out| {
                out.write_all(b"PK\x03\x04")?;
                out.flush()?;
                assert!(!target.exists());
                bail!("stopped with only part of the ZIP written");
            },
        );
        assert!(stopped.is_err());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn cancel_after_the_last_read_stops_before_publishing_the_zip() {
        let dir = common::tempdir().unwrap();
        let id = "late-TP53-archive-cancel";
        let task = Task::start(Some(id.to_string()));
        let packed = pack_into(dir.path(), "results", ".zip", &task.progress, |out| {
            let mut zip = ZipWriter::new(out);
            zip.start_file("TP53.tsv", SimpleFileOptions::default())?;
            zip.write_all(b"TP53\t1\n")?;
            finish(zip.finish()?)?;
            assert!(cancel(id));
            Ok(())
        });
        let reported = task.outcome(packed, "cannot compress results");
        assert!(
            reported
                .unwrap_err()
                .to_string()
                .starts_with(CANCELLED_ERROR)
        );
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn cancel_after_publication_keeps_the_completed_numbered_archive() {
        let dir = common::tempdir().unwrap();
        let existing = dir.path().join("results.zip");
        fs::write(&existing, b"GAPDH\t2\n").unwrap();
        let id = "published-TP53-archive-cancel";
        let task = Task::start(Some(id.to_string()));
        let packed = pack_into(dir.path(), "results", ".zip", &task.progress, |out| {
            let mut zip = ZipWriter::new(out);
            zip.start_file("TP53.tsv", SimpleFileOptions::default())?;
            zip.write_all(b"TP53\t1\n")?;
            finish(zip.finish()?)
        });
        assert!(!cancel(id));
        let path = task.outcome(packed, "cannot compress results").unwrap();
        assert_eq!(path, dir.path().join("results 2.zip"));
        let mut zip = ZipArchive::new(File::open(path).unwrap()).unwrap();
        let mut contents = String::new();
        zip.by_name("TP53.tsv")
            .unwrap()
            .read_to_string(&mut contents)
            .unwrap();
        assert_eq!(contents, "TP53\t1\n");
        assert_eq!(fs::read(&existing).unwrap(), b"GAPDH\t2\n");
    }

    mod free_names {
        //! A numbered free name ("results 2") never overwrites anything
        //! (`docs/design/property-tests-plan.md`, section 3.2): the names
        //! part of the rule, on real folders.
        use super::*;
        use proptest::prelude::*;

        /// What can already sit at a name.
        #[derive(Debug, Clone, Copy)]
        enum Taken {
            File,
            Folder,
            /// A link to nothing: still a name in use.
            DanglingLink,
            /// The same name in other letter case.
            OtherCase,
        }

        fn taken() -> impl Strategy<Value = Option<Taken>> {
            prop::option::of(prop_oneof![
                Just(Taken::File),
                Just(Taken::Folder),
                Just(Taken::DanglingLink),
                Just(Taken::OtherCase),
            ])
        }

        fn flip_case(name: &str) -> String {
            name.chars()
                .map(|c| {
                    if c.is_uppercase() {
                        c.to_lowercase().next().unwrap()
                    } else {
                        c.to_uppercase().next().unwrap()
                    }
                })
                .collect()
        }

        /// Makes what `taken` says at the `n`th numbered name, and returns
        /// the name used, with what a file there holds.
        fn make(dir: &Path, name: &str, n: u32, taken: Taken) -> (String, Option<Vec<u8>>) {
            let at = match taken {
                Taken::OtherCase => flip_case(&numbered(name, n, false)),
                _ => numbered(name, n, false),
            };
            let path = dir.join(&at);
            let bytes = format!("GAPDH\t{n}\n").into_bytes();
            match taken {
                Taken::File | Taken::OtherCase => {
                    fs::write(&path, &bytes).unwrap();
                    (at, Some(bytes))
                }
                Taken::Folder => {
                    fs::create_dir(&path).unwrap();
                    (at, None)
                }
                Taken::DanglingLink => {
                    std::os::unix::fs::symlink(dir.join("gone-TP53"), &path).unwrap();
                    (at, None)
                }
            }
        }

        /// The name picked, made or moved to is the first numbered name free
        /// in the folder (and in a scratch session's kept copy), and nothing
        /// already there changes. One temporary folder for every case
        /// (removing one looks for kernels), each case in its own folder.
        #[test]
        fn a_numbered_free_name_never_overwrites_anything() {
            let dir = common::tempdir().unwrap();
            // Does this disk tell letter case apart?
            fs::write(dir.path().join("Case"), b"").unwrap();
            let blind = dir.path().join("case").exists();
            let case = std::cell::Cell::new(0u32);
            let mut runner = proptest::test_runner::TestRunner::new(ProptestConfig {
                source_file: Some(file!()),
                ..ProptestConfig::default()
            });
            let inputs = (
                prop::sample::select(vec![
                    "GAPDH.tsv",
                    "results",
                    "TP53_counts.tsv.gz",
                    "reads.fastq.gz",
                    ".hidden",
                    "ACTB",
                ]),
                prop::collection::vec(taken(), 6),
                prop::option::of(prop::collection::vec(taken(), 6)),
            );
            runner
                .run(&inputs, |(name, here, kept)| {
                    case.set(case.get() + 1);
                    let root = dir.path().join(format!("case-{}", case.get()));
                    let folder = root.join("folder");
                    let mirror = root.join("kept");
                    fs::create_dir_all(&folder).unwrap();
                    fs::create_dir_all(&mirror).unwrap();
                    let mut made = Vec::new();
                    for (n, taken) in (1..).zip(&here) {
                        if let Some(taken) = taken {
                            made.push(make(&folder, name, n, *taken));
                        }
                    }
                    let mut made_kept = Vec::new();
                    for (n, taken) in (1..).zip(kept.iter().flatten()) {
                        if let Some(taken) = taken {
                            made_kept.push(make(&mirror, name, n, *taken));
                        }
                    }
                    let used = |names: &[(String, Option<Vec<u8>>)], candidate: &str| {
                        names.iter().any(|(at, _)| {
                            at == candidate
                                || (blind && at.to_lowercase() == candidate.to_lowercase())
                        })
                    };
                    let free_in = |n: u32, both: bool| {
                        let candidate = numbered(name, n, false);
                        !used(&made, &candidate) && !(both && used(&made_kept, &candidate))
                    };
                    let first_free = (1..).find(|n| free_in(*n, kept.is_some())).unwrap();
                    let picked = free_path_in(
                        &folder,
                        kept.is_some().then_some(mirror.as_path()),
                        name,
                        false,
                    )
                    .unwrap();
                    prop_assert_eq!(picked, folder.join(numbered(name, first_free, false)));

                    let (created, _file) =
                        create_free(&folder, |n| numbered(name, n, false)).unwrap();
                    let first_here = (1..).find(|n| free_in(*n, false)).unwrap();
                    prop_assert_eq!(&created, &folder.join(numbered(name, first_here, false)));
                    let staged = root.join("staged");
                    fs::write(&staged, b"BRCA1\t3\n").unwrap();
                    let moved = move_free(&staged, &folder, |n| numbered(name, n, false)).unwrap();
                    prop_assert!(moved != created);
                    prop_assert_eq!(fs::read(&moved).unwrap(), b"BRCA1\t3\n".to_vec());

                    let all = made
                        .iter()
                        .map(|m| (&folder, m))
                        .chain(made_kept.iter().map(|m| (&mirror, m)));
                    for (place, (at, bytes)) in all {
                        let path = place.join(at);
                        let meta = fs::symlink_metadata(&path).unwrap();
                        match bytes {
                            Some(bytes) => prop_assert_eq!(&fs::read(&path).unwrap(), bytes),
                            None => prop_assert!(meta.is_dir() || meta.file_type().is_symlink()),
                        }
                    }
                    Ok(())
                })
                .unwrap();
        }
    }
}

/// The rule Kani proves for every short name, and the property test tries
/// for longer ones (`docs/design/property-tests-plan.md`, sections 3.2 and
/// 3.8). Kani runs only in GitHub's Deep checks; normal builds leave out
/// the `proofs` module.
#[cfg(any(test, kani))]
mod rules {
    use super::*;

    /// An archive's name splits into its stem and its ending on a character
    /// boundary: the stem is the name's start and never empty, and the rest
    /// is one of its kind's endings, in any letter case.
    pub(super) fn archive_names_split_whole(name: &str) {
        let Some((kind, stem)) = archive_kind(name) else {
            return;
        };
        assert!(!stem.is_empty() && name.starts_with(stem));
        // Read in place, without a lower-case copy of unknown length.
        let ending = name.get(stem.len()..).unwrap();
        let endings: &[&str] = match kind {
            Kind::TarGz => &[".tar.gz", ".tgz"],
            Kind::Zip => &[".zip"],
            Kind::Gzip => &[".gz", ".bgz"],
        };
        assert!(
            endings
                .iter()
                .any(|known| ending.eq_ignore_ascii_case(known))
        );
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use proptest::prelude::*;

        /// A name, maybe with letters that change length when lower-cased
        /// by Unicode's rules, then an ending in mixed case, or none.
        fn name() -> impl Strategy<Value = String> {
            (
                prop::collection::vec(
                    prop::sample::select(vec!['T', 'P', '5', '3', '.', ' ', 'é', 'İ', 'ẞ', '🧬']),
                    0..10,
                ),
                prop::sample::select(vec![
                    "", ".tar.gz", ".TAR.GZ", ".Tgz", ".zip", ".ZIP", ".gz", ".bgz", ".gZ", "gz",
                ]),
            )
                .prop_map(|(stem, ending)| {
                    format!("{}{ending}", stem.into_iter().collect::<String>())
                })
        }

        proptest! {
            #[test]
            fn an_archive_name_splits_into_stem_and_ending_on_a_character_boundary(
                name in name(),
            ) {
                archive_names_split_whole(&name);
            }
        }
    }

    /// Kani's proof: every name of up to 5 bytes of UTF-8 (was 8, which
    /// ran out of memory in two minutes, 2026-12-06), one length at a time
    /// (`crate::kani_inputs`): one letter before ".tgz", ".zip" or ".bgz",
    /// a character of up to two bytes before ".gz", in any letter case,
    /// or a name that only looks like one ("a.gZ", "a.tg", "gz"). The
    /// ".tar.gz" ending needs 8 and is left to the property test: it is
    /// ASCII like the others, so its cut is read the same way. The unwind
    /// limit is the 6 lengths tried, plus one.
    #[cfg(kani)]
    mod proofs {
        use super::*;
        use crate::kani_inputs::every_text;

        #[kani::proof]
        #[kani::unwind(7)]
        fn an_archive_name_splits_into_stem_and_ending_on_a_character_boundary() {
            every_text::<5>(archive_names_split_whole);
        }
    }
}
