//! Pinned GENCODE files and shared Salmon indexes, with one builder per
//! release and a shared lease held by every job using an index.

use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::ExitStatusExt;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, ensure};
use flate2::read::MultiGzDecoder;
use md5::{Digest, Md5};
use sandhill_proto::{
    ReadsIndex, ReadsOrganism, ReadsReferenceEntry, ReadsReferenceFile, ReadsReferencePlan,
    ReadsReferenceUsed, ReadsReferences, ReadsTransfer, hex,
};
use serde::{Deserialize, Serialize};

use super::failure;
use crate::quick::{download, install, record};

const EBI: &str = "https://ftp.ebi.ac.uk/pub/databases/gencode";
const MARKER: &str = ".sandhill-reference";
const RECEIPT: &str = "reference.json";

struct FilePin {
    name: &'static str,
    md5: &'static str,
    bytes: u64,
}

struct Pin {
    release: &'static str,
    genome: &'static str,
    files: [FilePin; 3],
}

fn pin(organism: ReadsOrganism) -> Pin {
    match organism {
        ReadsOrganism::Human => Pin {
            release: "50",
            genome: "GRCh38.p14",
            files: [
                FilePin {
                    name: "gencode.v50.transcripts.fa.gz",
                    md5: "4d5bd41b247480e12c0b370490f52ddd",
                    bytes: 183_554_921,
                },
                FilePin {
                    name: "gencode.v50.chr_patch_hapl_scaff.annotation.gtf.gz",
                    md5: "571bf54d2596ecd356ec3a442af36bf5",
                    bytes: 128_722_279,
                },
                FilePin {
                    name: "GRCh38.primary_assembly.genome.fa.gz",
                    md5: "da1a11258be075cfa7af718162c894e7",
                    bytes: 845_635_028,
                },
            ],
        },
        ReadsOrganism::Mouse => Pin {
            release: "M39",
            genome: "GRCm39",
            files: [
                FilePin {
                    name: "gencode.vM39.transcripts.fa.gz",
                    md5: "9926a56585ecc29f63b61ad425d6db8f",
                    bytes: 135_512_511,
                },
                FilePin {
                    name: "gencode.vM39.chr_patch_hapl_scaff.annotation.gtf.gz",
                    md5: "eacf5358a4809232ebf71f39fd9b4951",
                    bytes: 91_741_344,
                },
                FilePin {
                    name: "GRCm39.primary_assembly.genome.fa.gz",
                    md5: "bffa410b822ae1518413091fed1e4aa8",
                    bytes: 774_679_166,
                },
            ],
        },
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Locations {
    current: Option<PathBuf>,
    previous: Vec<PathBuf>,
}

fn prefs(record: &Path) -> PathBuf {
    record.with_file_name("reads-reference-folders.json")
}

fn locations(record: &Path) -> Result<Locations> {
    match fs::read(prefs(record)) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(Locations::default()),
        Err(err) => Err(err.into()),
    }
}

fn default_root() -> Result<PathBuf> {
    let home = install::home().context("Sandhill couldn't find the home folder.")?;
    Ok(home.canonicalize()?.join(".sandhill/references"))
}

pub(crate) fn root(record: &Path) -> Result<PathBuf> {
    locations(record)?.current.map_or_else(default_root, Ok)
}

pub(crate) fn set_root(record: &Path, chosen: Option<&str>) -> Result<ReadsReferences> {
    let mut locations = locations(record)?;
    if let Some(old) = locations.current.take()
        && !locations.previous.contains(&old)
    {
        locations.previous.push(old);
    }
    locations.current = chosen.map(|path| normalize(Path::new(path))).transpose()?;
    crate::files::write_atomic(&prefs(record), &serde_json::to_vec_pretty(&locations)?)?;
    list(record)
}

fn all_roots(record: &Path) -> Result<Vec<PathBuf>> {
    let locations = locations(record)?;
    let mut roots = vec![default_root()?];
    roots.extend(locations.current);
    roots.extend(locations.previous);
    roots.sort_unstable();
    roots.dedup();
    Ok(roots)
}

pub(super) fn normalize(path: &Path) -> Result<PathBuf> {
    ensure!(
        path.is_absolute() && !path.components().any(|c| c == Component::ParentDir),
        "Choose a full path for the reference folder."
    );
    let parent = path
        .ancestors()
        .find(|parent| parent.exists())
        .context("Can't reach the reference folder.")?;
    ensure!(parent.is_dir(), "{} isn't a folder.", parent.display());
    let suffix = path.strip_prefix(parent)?;
    let parent = parent.canonicalize()?;
    if suffix.as_os_str().is_empty() {
        Ok(parent)
    } else {
        Ok(parent.join(suffix))
    }
}

pub(super) fn writable(path: &Path) -> bool {
    let Some(dir) = path.ancestors().find(|p| p.is_dir()) else {
        return false;
    };
    let Ok(dir) = std::ffi::CString::new(dir.as_os_str().as_encoded_bytes()) else {
        return false;
    };
    // SAFETY: access reads permissions for a non-null NUL-terminated path.
    unsafe { libc::access(dir.as_ptr(), libc::W_OK | libc::X_OK) == 0 }
}

fn key(index: ReadsIndex, salmon: &str) -> String {
    format!("{}-salmon-{salmon}", index.name())
}

fn specification(
    root: &Path,
    organism: ReadsOrganism,
    index: ReadsIndex,
    salmon: &str,
) -> (ReadsReferenceUsed, Vec<ReadsReferenceFile>) {
    let pins = pin(organism);
    let at = root
        .join(format!("{}-{}", organism.name(), pins.release))
        .join(key(index, salmon));
    let reference = ReadsReferenceUsed {
        organism,
        release: pins.release.into(),
        genome: pins.genome.into(),
        index,
        folder: at.to_string_lossy().into_owned(),
        salmon_version: salmon.into(),
    };
    let files = pins
        .files
        .into_iter()
        .take(if index == ReadsIndex::Small { 2 } else { 3 })
        .map(|file| ReadsReferenceFile {
            name: file.name.into(),
            bytes: file.bytes,
            md5: file.md5.into(),
            url: format!(
                "{EBI}/Gencode_{}/release_{}/{}",
                organism.name(),
                pins.release,
                file.name
            ),
            ready: false,
        })
        .collect();
    (reference, files)
}

pub(super) fn planned(
    root: &Path,
    organism: ReadsOrganism,
    index: ReadsIndex,
    salmon: &str,
) -> ReadsReferencePlan {
    let (reference, mut files) = specification(root, organism, index, salmon);
    let at = Path::new(&reference.folder);
    let release = at.parent().expect("a reference release");
    let sources = release.join("sources");
    let managed = managed(release);
    if managed && sources.symlink_metadata().is_ok_and(|info| info.is_dir()) {
        for file in &mut files {
            file.ready =
                check_download(&sources.join(&file.name), file, &|| Ok(())).unwrap_or(false);
        }
    }
    let index_ready = managed
        && receipt(at)
            .is_ok_and(|saved| saved.reference == reference && matches_receipt(at, &saved));
    let ready = index_ready && files.iter().all(|file| file.ready);
    let (build_bytes, build_seconds) = build_cost(organism, index);
    let note = match index {
        ReadsIndex::Small => {
            "The smaller index uses transcripts. Some look-alike genes may receive slightly more reads."
        }
        ReadsIndex::Full => {
            "The full index also uses the genome to identify reads from outside known transcripts."
        }
    };
    ReadsReferencePlan {
        reference,
        ready,
        download_bytes: files
            .iter()
            .filter(|file| !file.ready)
            .map(|file| file.bytes)
            .sum(),
        files,
        build_bytes: if index_ready { 0 } else { build_bytes },
        build_seconds: if index_ready { 0 } else { build_seconds },
        note: note.into(),
    }
}

fn build_cost(organism: ReadsOrganism, index: ReadsIndex) -> (u64, u64) {
    match (organism, index) {
        (ReadsOrganism::Human, ReadsIndex::Small) => (4_700_000_000, 11),
        (ReadsOrganism::Mouse, ReadsIndex::Small) => (3_000_000_000, 8),
        (_, ReadsIndex::Full) => (22_000_000_000, 186),
    }
}

pub(super) fn parts(reference: &ReadsReferenceUsed) -> Result<(&Path, &Path)> {
    let folder = Path::new(&reference.folder);
    ensure!(
        folder.is_absolute(),
        "The reference folder must be a full path."
    );
    let release = folder.parent().context("The reference folder has moved.")?;
    ensure!(
        folder.file_name().and_then(|name| name.to_str())
            == Some(&key(reference.index, &reference.salmon_version)),
        "The reference index folder has moved."
    );
    Ok((release, folder))
}

pub(super) fn sources(
    reference: &ReadsReferencePlan,
) -> Result<(PathBuf, Option<PathBuf>, PathBuf)> {
    let (release, _) = parts(&reference.reference)?;
    let base = release.join("sources");
    let path = |i| -> Option<PathBuf> {
        let file: &ReadsReferenceFile = reference.files.get(i)?;
        Some(base.join(&file.name))
    };
    Ok((
        path(0).context("Missing transcript source")?,
        path(2),
        path(1).context("Missing annotation source")?,
    ))
}

#[derive(Serialize, Deserialize)]
struct Receipt {
    reference: ReadsReferenceUsed,
    built_on: String,
    index_identity: String,
    bytes: u64,
    #[serde(default)]
    files: Vec<ReadsReferenceFile>,
}

fn receipt(folder: &Path) -> Result<Receipt> {
    ensure!(
        fs::symlink_metadata(folder)?.is_dir(),
        "This reference folder has moved."
    );
    Ok(serde_json::from_slice(&fs::read(folder.join(RECEIPT))?)?)
}

fn matches_receipt(folder: &Path, saved: &Receipt) -> bool {
    record::directory_identity(&folder.join("index")).as_deref() == Some(&saved.index_identity)
}

fn file_size(path: &Path) -> Option<u64> {
    let meta = fs::symlink_metadata(path).ok()?;
    meta.is_file().then_some(meta.len())
}

fn managed(release: &Path) -> bool {
    fs::symlink_metadata(release).is_ok_and(|info| info.is_dir())
        && fs::read_to_string(release.join(MARKER)).is_ok_and(|text| text == "GENCODE")
}

fn release_lock(release: &Path, wait: bool) -> io::Result<File> {
    open_lock(&release.join(".build.lock"), wait, false)
}

fn usage_lock(folder: &Path, shared: bool) -> io::Result<File> {
    let release = folder.parent().expect("a release folder");
    let name = folder
        .file_name()
        .expect("an index folder")
        .to_string_lossy();
    open_lock(&release.join(format!(".{name}.lock")), shared, shared)
}

fn open_lock(path: &Path, wait: bool, shared: bool) -> io::Result<File> {
    let file = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)?;
    if shared {
        file.lock_shared()?;
    } else if wait {
        file.lock()?;
    } else {
        file.try_lock().map_err(io::Error::from)?;
    }
    Ok(file)
}

fn make_release(release: &Path) -> Result<()> {
    let root = release.parent().context("The reference root has moved.")?;
    fs::create_dir_all(root)?;
    ensure!(
        root.canonicalize()? == root,
        "The reference folder points to another location."
    );
    let _lock = open_lock(&root.join(".sandhill-references.lock"), true, false)?;
    if !release.exists() {
        // Rename a finished empty release into place, so a stop cannot leave
        // an unmarked folder at the final path.
        let temporary = tempfile::tempdir_in(root)?;
        fs::write(temporary.path().join(MARKER), "GENCODE")?;
        fs::create_dir(temporary.path().join("sources"))?;
        fs::rename(temporary.path(), release)?;
    }
    ensure!(
        managed(release) && fs::symlink_metadata(release.join("sources"))?.is_dir(),
        "The reference folder already exists and doesn't belong to Sandhill."
    );
    Ok(())
}

pub(super) enum Update {
    Waiting,
    Download(ReadsTransfer),
    Building,
}

fn check_download(
    path: &Path,
    expected: &ReadsReferenceFile,
    check: &dyn Fn() -> Result<()>,
) -> Result<bool> {
    if file_size(path) != Some(expected.bytes) {
        return Ok(false);
    }
    let mut input = File::open(path)?;
    let mut digest = Md5::new();
    let mut buffer = vec![0; 512 * 1024];
    loop {
        check()?;
        let n = input.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        digest.update(&buffer[..n]);
    }
    Ok(hex(&digest.finalize()) == expected.md5)
}

fn fetch(
    agent: &ureq::Agent,
    file: &ReadsReferenceFile,
    destination: &Path,
    check: &dyn Fn() -> Result<()>,
    mut progress: impl FnMut(u64) -> Result<()>,
) -> Result<()> {
    let parent = destination
        .parent()
        .context("No folder for the reference download.")?;
    let part = parent.join(format!(".{}.part", file.name));
    let result = download::retry(
        || {
            check()?;
            progress(0)?;
            let mut body = download::Body::open(agent.get(&file.url).call()?)?;
            let mut output = fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .mode(0o600)
                .custom_flags(libc::O_NOFOLLOW)
                .open(&part)?;
            let mut digest = Md5::new();
            let mut buffer = vec![0; 512 * 1024];
            let mut last = Instant::now();
            loop {
                check()?;
                let n = body.read(&mut buffer)?;
                if n == 0 {
                    break;
                }
                ensure!(
                    body.bytes <= file.bytes,
                    "{} is larger than the pinned file.",
                    file.name
                );
                digest.update(&buffer[..n]);
                output.write_all(&buffer[..n])?;
                if last.elapsed() >= Duration::from_millis(200) {
                    progress(body.bytes)?;
                    last = Instant::now();
                }
            }
            check()?;
            if body.bytes != file.bytes {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "The connection ended before the reference file arrived.",
                )
                .into());
            }
            ensure!(
                hex(&digest.finalize()) == file.md5,
                "The download for {} doesn't match GENCODE's checksum. Sandhill discarded it.",
                file.name
            );
            output.sync_all()?;
            fs::rename(&part, destination)?;
            progress(body.bytes)?;
            Ok(())
        },
        |error| {
            download::http_busy(error)
                || matches!(
                    download::connection_error(error),
                    Some(
                        io::ErrorKind::UnexpectedEof
                            | io::ErrorKind::ConnectionReset
                            | io::ErrorKind::ConnectionAborted
                            | io::ErrorKind::TimedOut
                    )
                )
        },
        || {
            check()?;
            std::thread::sleep(Duration::from_millis(500));
            Ok(())
        },
    );
    if result.is_err() {
        let _ = fs::remove_file(part);
    }
    result.with_context(|| format!("Couldn't download {} from GENCODE.", file.name))
}

#[cfg(test)]
pub(super) fn prepare(
    reference: &ReadsReferencePlan,
    salmon: &Path,
    threads: u32,
    check: &dyn Fn() -> Result<()>,
    mut progress: impl FnMut(Update) -> Result<()>,
) -> Result<File> {
    prepare_with(reference, salmon, threads, false, check, &mut progress)
}

pub(super) fn prepare_approved(
    reference: &ReadsReferencePlan,
    salmon: &Path,
    threads: u32,
    check: &dyn Fn() -> Result<()>,
    mut progress: impl FnMut(Update) -> Result<()>,
) -> Result<File> {
    let (release, _) = parts(&reference.reference)?;
    let root = release
        .parent()
        .context("The reference folder has moved.")?;
    let (expected, files) = specification(
        root,
        reference.reference.organism,
        reference.reference.index,
        &super::tools::salmon_version(),
    );
    ensure!(
        expected == reference.reference
            && files.len() == reference.files.len()
            && files.iter().zip(&reference.files).all(|(a, b)| {
                a.name == b.name && a.bytes == b.bytes && a.url == b.url && a.md5 == b.md5
            }),
        "The reference pins have changed. Review the reference again."
    );
    prepare_with(reference, salmon, threads, true, check, &mut progress)
}

fn prepare_with(
    reference: &ReadsReferencePlan,
    salmon: &Path,
    threads: u32,
    approved: bool,
    check: &dyn Fn() -> Result<()>,
    progress: &mut impl FnMut(Update) -> Result<()>,
) -> Result<File> {
    let (release, at) = parts(&reference.reference)?;
    check()?;
    make_release(release)?;
    let lease = usage_lock(at, true)?;
    progress(Update::Waiting)?;
    let _building = loop {
        check()?;
        match release_lock(release, false) {
            Ok(lock) => break lock,
            Err(err) if err.kind() == io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(250));
            }
            Err(err) => return Err(err.into()),
        }
    };
    clean_while_locked(reference)?;
    let source = release.join("sources");
    let mut missing = Vec::new();
    for file in &reference.files {
        let path = source.join(&file.name);
        if !check_download(&path, file, check)? {
            ensure!(
                !approved || !file.ready,
                "{} has changed since the review. Review the reference again.",
                file.name
            );
            missing.push(file);
        }
    }
    let total = missing.iter().map(|f| f.bytes).sum();
    if approved {
        ensure!(
            !reference.ready || at.is_dir(),
            "The reviewed reference has been removed."
        );
        if total > 0 || !at.is_dir() {
            super::plan::check_disk(
                release,
                "GENCODE reference",
                reference.build_bytes.saturating_add(total),
            )
            .map_err(|err| {
                failure::Reported(failure::reference_folder(
                    &release.to_string_lossy(),
                    &err.to_string(),
                ))
            })?;
        }
    }
    let agent = download::agent();
    let mut done = 0;
    for file in missing {
        fetch(&agent, file, &source.join(&file.name), check, |bytes| {
            progress(Update::Download(ReadsTransfer {
                file: file.name.clone(),
                bytes: done + bytes,
                total_bytes: total,
            }))
        })
        .map_err(|error| {
            if approved
                && error.chain().any(|cause| {
                    cause.downcast_ref::<io::Error>().is_some_and(|error| {
                        error.kind() == io::ErrorKind::PermissionDenied
                            || matches!(error.raw_os_error(), Some(libc::ENOSPC | libc::EDQUOT))
                    })
                })
            {
                return error.context(failure::Reported(failure::reference_folder(
                    &release.to_string_lossy(),
                    "Writing the download failed.",
                )));
            }
            error
        })?;
        done += file.bytes;
    }
    if at.symlink_metadata().is_ok() {
        let saved = receipt(at)?;
        ensure!(
            saved.reference == reference.reference && matches_receipt(at, &saved),
            "Someone changed the installed reference. Choose a different reference folder to build a fresh one."
        );
        return Ok(lease);
    }
    progress(Update::Building)?;
    check()?;
    let build = building_path(at);
    fs::create_dir(&build)?;
    let result = build_index(reference, salmon, threads, &build, check).and_then(|()| {
        let index = build.join("index");
        let saved = Receipt {
            reference: reference.reference.clone(),
            built_on: record::today(),
            index_identity: record::directory_identity(&index)
                .context("Couldn't identify the built index.")?,
            bytes: bytes(&index)?,
            files: reference
                .files
                .iter()
                .cloned()
                .map(|mut file| {
                    file.ready = true;
                    file
                })
                .collect(),
        };
        crate::files::write_atomic(&build.join(RECEIPT), &serde_json::to_vec_pretty(&saved)?)?;
        fs::rename(&build, at)?;
        Ok(())
    });
    if result.is_err() {
        let _ = fs::remove_dir_all(build);
    }
    result?;
    Ok(lease)
}

fn build_index(
    reference: &ReadsReferencePlan,
    salmon: &Path,
    threads: u32,
    build: &Path,
    check: &dyn Fn() -> Result<()>,
) -> Result<()> {
    let (transcript, genome, _) = sources(reference)?;
    let index = build.join("index");
    let mut command = if cfg!(target_os = "linux") {
        let mut command = Command::new("nice");
        command.args(["-n", "10"]).arg(salmon);
        command
    } else {
        Command::new(salmon)
    };
    command
        .args(["index", "--gencode", "--no-version-check", "--threads"])
        .arg(threads.to_string())
        .arg("--index")
        .arg(&index)
        .arg("--transcripts")
        .arg(&transcript);
    if let Some(genome) = genome {
        let decoys = build.join("decoys.txt");
        let mut out = File::create(&decoys)?;
        let mut input = BufReader::new(MultiGzDecoder::new(File::open(&genome)?));
        let mut line = Vec::new();
        while input.read_until(b'\n', &mut line)? != 0 {
            if let Some(header) = line.strip_prefix(b">") {
                check()?;
                let id = header
                    .split(u8::is_ascii_whitespace)
                    .next()
                    .context("The genome FASTA has an empty name.")?;
                ensure!(!id.is_empty(), "The genome FASTA has an empty name.");
                out.write_all(id)?;
                out.write_all(b"\n")?;
            }
            line.clear();
        }
        command.arg(&genome).arg("--decoys").arg(&decoys);
    }
    println!(
        "Building GENCODE {} ({}) with {} threads.",
        reference.reference.release,
        reference.reference.index.name(),
        threads
    );
    let log = build.join("salmon-index.log");
    let redirect = File::create(&log)?;
    let status = command
        .stdout(redirect.try_clone()?)
        .stderr(redirect)
        .status()
        .map_err(|error| match error.kind() {
            io::ErrorKind::NotFound | io::ErrorKind::PermissionDenied => anyhow::Error::new(error)
                .context(failure::Reported(failure::missing_tool("Salmon"))),
            _ => error.into(),
        })?;
    io::copy(&mut File::open(&log)?, &mut io::stdout().lock())?;
    check()?;
    if !status.success() {
        let text = failure::log_tail(&log);
        if text.contains("No space left") || text.contains("Permission denied") {
            return Err(failure::Reported(failure::reference_folder(
                &reference.reference.folder,
                "Writing the index failed.",
            ))
            .into());
        }
        if matches!(status.code(), Some(126 | 127)) {
            return Err(failure::Reported(failure::missing_tool("Salmon")).into());
        }
        let issue = failure::classify(
            sandhill_proto::ReadsStage::BuildingIndex,
            None,
            None,
            &text,
            status.signal() == Some(libc::SIGKILL),
        );
        if issue.kind == sandhill_proto::ReadsFailureKind::Memory {
            return Err(failure::Reported(failure::memory(
                true,
                None,
                crate::system::memory().map(|m| m.total),
                reference.reference.index == ReadsIndex::Full,
            ))
            .into());
        }
        return Err(failure::Reported(issue)).context("Salmon couldn't build the reference index.");
    }
    fs::remove_file(log)?;
    Ok(())
}

fn building_path(at: &Path) -> PathBuf {
    at.with_file_name(format!(
        ".building-{}",
        at.file_name().expect("index name").to_string_lossy()
    ))
}

fn clean_while_locked(reference: &ReadsReferencePlan) -> Result<()> {
    let (release, at) = parts(&reference.reference)?;
    let build = building_path(at);
    if fs::symlink_metadata(&build).is_ok_and(|meta| meta.is_dir()) {
        fs::remove_dir_all(build)?;
    }
    for file in &reference.files {
        let part = release.join("sources").join(format!(".{}.part", file.name));
        if fs::symlink_metadata(&part).is_ok_and(|meta| meta.is_file()) {
            fs::remove_file(part)?;
        }
    }
    Ok(())
}

pub(super) fn clean_stopped(reference: &ReadsReferencePlan) -> Result<()> {
    let (release, _) = parts(&reference.reference)?;
    if managed(release)
        && let Ok(_building) = release_lock(release, false)
    {
        clean_while_locked(reference)?;
    }
    Ok(())
}

pub(super) fn bytes(path: &Path) -> Result<u64> {
    let info = fs::symlink_metadata(path)?;
    if info.is_dir() {
        fs::read_dir(path)?.try_fold(0_u64, |sum, entry| {
            Ok(sum.saturating_add(bytes(&entry?.path())?))
        })
    } else {
        Ok(info.len())
    }
}

pub(crate) fn list(record: &Path) -> Result<ReadsReferences> {
    let mut entries = Vec::new();
    for root in all_roots(record)? {
        let Ok(releases) = fs::read_dir(root) else {
            continue;
        };
        for release in releases.flatten().filter(|entry| managed(&entry.path())) {
            let release = release.path();
            let indexes: Vec<_> = fs::read_dir(&release)?
                .flatten()
                .filter_map(|index| {
                    let path = index.path();
                    let saved = receipt(&path).ok()?;
                    (Path::new(&saved.reference.folder) == path).then_some((path, saved))
                })
                .collect();
            let any = indexes.first().map(|(_, saved)| saved);
            let shared = any
                .and_then(|saved| owned_sources(&release, saved).ok())
                .unwrap_or_default();
            let source_bytes = shared
                .iter()
                .filter(|file| {
                    file_size(&release.join("sources").join(&file.name)) == Some(file.bytes)
                })
                .map(|file| file.bytes)
                .sum::<u64>();
            let last = indexes.len() == 1;
            for (path, saved) in indexes {
                let in_use = usage_lock(&path, false).is_err();
                let intact = matches_receipt(&path, &saved);
                let bytes = bytes(&path).unwrap_or(saved.bytes);
                let downloads_next_time = if last {
                    saved.files.iter().map(|file| file.bytes).sum()
                } else {
                    saved
                        .files
                        .iter()
                        .filter(|file| {
                            file_size(&release.join("sources").join(&file.name)) != Some(file.bytes)
                        })
                        .map(|file| file.bytes)
                        .sum()
                };
                let build_seconds = (pin(saved.reference.organism).release
                    == saved.reference.release)
                    .then(|| build_cost(saved.reference.organism, saved.reference.index).1);
                entries.push(ReadsReferenceEntry {
                    reference: saved.reference,
                    built_on: saved.built_on,
                    bytes,
                    in_use,
                    intact,
                    source_bytes,
                    removable_bytes: if last {
                        bytes.saturating_add(source_bytes)
                    } else {
                        bytes
                    },
                    downloads_next_time,
                    build_seconds,
                    analyses: Vec::new(),
                });
            }
        }
    }
    entries.sort_by(|a, b| a.reference.folder.cmp(&b.reference.folder));
    Ok(ReadsReferences {
        folder: root(record)?.to_string_lossy().into_owned(),
        entries,
    })
}

fn owned_sources(release: &Path, receipt: &Receipt) -> Result<Vec<ReadsReferenceFile>> {
    let source = release.join("sources");
    if !source.symlink_metadata().is_ok_and(|meta| meta.is_dir()) {
        return Ok(Vec::new());
    }
    let reference = &receipt.reference;
    let mut files = if pin(reference.organism).release == reference.release {
        specification(
            release.parent().context("The reference root has moved.")?,
            reference.organism,
            ReadsIndex::Full,
            &reference.salmon_version,
        )
        .1
    } else {
        Vec::new()
    };
    for file in &receipt.files {
        let mut path = Path::new(&file.name).components();
        if matches!(path.next(), Some(Component::Normal(_)))
            && path.next().is_none()
            && !files.iter().any(|known| known.name == file.name)
        {
            files.push(file.clone());
        }
    }
    Ok(files)
}

pub(crate) fn remove(record: &Path, reference: &ReadsReferenceUsed) -> Result<ReadsReferences> {
    let (release, at) = parts(reference)?;
    ensure!(
        release
            .parent()
            .is_some_and(|p| all_roots(record).is_ok_and(|roots| roots.contains(&p.to_path_buf())))
            && at.canonicalize()? == at
            && managed(release),
        "This is not a managed reference folder."
    );
    let _lease = usage_lock(at, false).context("A reads job is using this reference.")?;
    let _builder =
        release_lock(release, false).context("A reads job is preparing this reference.")?;
    let saved = receipt(at)?;
    ensure!(
        saved.reference == *reference && matches_receipt(at, &saved),
        "The reference has changed since Sandhill built it."
    );
    fs::remove_dir_all(at)?;
    // The checked downloads are shared by both index sizes.
    if !fs::read_dir(release)?
        .flatten()
        .any(|entry| receipt(&entry.path()).is_ok())
    {
        for file in owned_sources(release, &saved)? {
            let path = release.join("sources").join(&file.name);
            if check_download(&path, &file, &|| Ok(()))? {
                fs::remove_file(path)?;
            }
        }
    }
    list(record)
}

#[cfg(test)]
pub(super) mod tests;
