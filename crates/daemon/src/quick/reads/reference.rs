//! Checked reference sources and shared Salmon indexes, with one builder
//! per release and a shared lease held by every job using an index.

use std::fs::{self, File};
use std::io::{self, BufRead, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::ExitStatusExt;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, ensure};
use md5::{Digest, Md5};
use sandhill_proto::{
    ReadsIndex, ReadsOrganism, ReadsReferenceEntry, ReadsReferenceFile, ReadsReferenceInput,
    ReadsReferenceOrigin, ReadsReferencePlan, ReadsReferenceRole as Role, ReadsReferenceSpecies,
    ReadsReferenceUsed, ReadsReferences, ReadsSelection, ReadsTransfer, hex,
};
use serde::{Deserialize, Serialize};
use sha2::Sha256;

use super::{FileLock, failure};
use crate::quick::{download, install, record};

mod annotation;
pub(super) mod atac;
pub(super) mod barcodes;
mod catalog;
pub(super) mod cells;
mod custom;
pub(in crate::quick::reads) mod pipeline;
pub(in crate::quick::reads) mod spike;
pub(crate) mod transfer;

const EBI: &str = "https://ftp.ebi.ac.uk/pub/databases/gencode";
const MARKER: &str = ".sandhill-reference";
const RECEIPT: &str = "reference.json";
const SOURCE_RECEIPT: &str = "sources.json";
const MANAGED_REFERENCE: &str = "Sandhill RNA-seq reference";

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

fn pin(organism: ReadsOrganism) -> Option<Pin> {
    Some(match organism {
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
        ReadsOrganism::Other => return None,
    })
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

fn key(index: ReadsIndex, version: &str) -> String {
    if index == ReadsIndex::SingleCell {
        format!("singlecell-piscem-{version}")
    } else {
        format!("{}-salmon-{version}", index.name())
    }
}

fn official(
    root: &Path,
    reference: &ReadsReferenceUsed,
) -> Result<(ReadsReferenceUsed, Vec<ReadsReferenceFile>)> {
    match &reference.origin {
        ReadsReferenceOrigin::Gencode => specification(
            root,
            reference.organism,
            reference.index,
            &reference.salmon_version,
        ),
        ReadsReferenceOrigin::Ensembl { species, .. } => {
            ensembl(root, species, reference.index, &reference.salmon_version)
        }
        ReadsReferenceOrigin::Files { .. } => anyhow::bail!(
            "These are your own reference files. Choose the files on the device that will count the reads."
        ),
    }
}

fn local_pins(root: &Path, reference: &ReadsReferenceUsed) -> Result<SourceReceipt> {
    // A request may name a remote folder. Reconstruct the local destination
    // solely from the catalog and compare all the other metadata.
    ensure!(
        reference.salmon_version == super::tools::index_version(reference.index),
        "This reference uses a different tool version. Review the count again."
    );
    let (local, files) = official(root, reference)?;
    let mut remote = reference.clone();
    remote.folder.clone_from(&local.folder);
    ensure!(
        remote == local,
        "The reference pins have changed. Review the count again."
    );
    Ok(SourceReceipt {
        reference: local,
        files,
    })
}

fn specification(
    root: &Path,
    organism: ReadsOrganism,
    index: ReadsIndex,
    salmon: &str,
) -> Result<(ReadsReferenceUsed, Vec<ReadsReferenceFile>)> {
    let pins = pin(organism).context("Choose a published human or mouse reference.")?;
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
        origin: ReadsReferenceOrigin::Gencode,
    };
    let files = pins
        .files
        .into_iter()
        .zip([Role::Transcripts, Role::Annotation, Role::Genome])
        .filter(|(_, role)| match index {
            ReadsIndex::Small => *role != Role::Genome,
            ReadsIndex::Full => true,
            ReadsIndex::SingleCell => *role != Role::Transcripts,
        })
        .map(|(f, role)| ReadsReferenceFile {
            name: f.name.into(),
            bytes: f.bytes,
            md5: f.md5.into(),
            url: format!(
                "{EBI}/Gencode_{}/release_{}/{}",
                organism.name(),
                pins.release,
                f.name
            ),
            ready: false,
            sha256: None,
            role: (index == ReadsIndex::SingleCell).then_some(role),
            input: None,
        })
        .collect();
    Ok((reference, files))
}

fn ensembl(
    root: &Path,
    species: &str,
    index: ReadsIndex,
    salmon: &str,
) -> Result<(ReadsReferenceUsed, Vec<ReadsReferenceFile>)> {
    let species = catalog::find(species)?;
    let info = species.summary();
    let at = root
        .join(format!("ensembl-{}-{}", info.species, info.release))
        .join(key(index, salmon));
    Ok((
        ReadsReferenceUsed {
            organism: ReadsOrganism::Other,
            release: info.release,
            genome: info.genome,
            index,
            folder: at.to_string_lossy().into_owned(),
            salmon_version: salmon.into(),
            origin: species.origin(),
        },
        species.files(index),
    ))
}

fn from_files(
    root: &Path,
    origin: ReadsReferenceOrigin,
    index: ReadsIndex,
    salmon: &str,
) -> ReadsReferenceUsed {
    let ReadsReferenceOrigin::Files { fingerprint, .. } = &origin else {
        unreachable!("a file choice");
    };
    let at = root
        .join(format!("files-{fingerprint}"))
        .join(key(index, salmon));
    ReadsReferenceUsed {
        organism: ReadsOrganism::Other,
        release: format!("SHA-256 {}", &fingerprint[..12]),
        genome: "User-supplied".into(),
        index,
        folder: at.to_string_lossy().into_owned(),
        salmon_version: salmon.into(),
        origin,
    }
}

pub(crate) fn organisms() -> Vec<ReadsReferenceSpecies> {
    [
        (
            ReadsOrganism::Human,
            "homo_sapiens",
            "Human",
            "Homo sapiens",
        ),
        (
            ReadsOrganism::Mouse,
            "mus_musculus",
            "Mouse",
            "Mus musculus",
        ),
    ]
    .into_iter()
    .map(|(organism, id, name, scientific)| {
        let pins = pin(organism).expect("a GENCODE species");
        ReadsReferenceSpecies {
            organism,
            species: id.into(),
            name: name.into(),
            scientific_name: scientific.into(),
            provider: "GENCODE".into(),
            release: pins.release.into(),
            genome: pins.genome.into(),
        }
    })
    .chain(catalog::list())
    .collect()
}

pub(super) fn selection_name(selection: &ReadsSelection, single_cell: bool) -> Result<String> {
    match (&selection.reference, selection.organism) {
        (None, ReadsOrganism::Human | ReadsOrganism::Mouse) => Ok(selection.organism.name().into()),
        (Some(ReadsReferenceInput::Ensembl { species }), ReadsOrganism::Other) => {
            Ok(catalog::find(species)?.summary().name)
        }
        (Some(input @ ReadsReferenceInput::Files { name, .. }), ReadsOrganism::Other)
            if !name.trim().is_empty() =>
        {
            if single_cell {
                custom::require_cell_inputs(input)?;
            }
            Ok(name.trim().into())
        }
        _ => anyhow::bail!(
            "Choose human, mouse, an Ensembl species, or name your own reference files."
        ),
    }
}

pub(crate) fn inspect_files(
    input: &ReadsReferenceInput,
    single_cell: bool,
) -> sandhill_proto::ReadsReferenceCheck {
    custom::inspect(input, single_cell)
}

pub(super) fn plan_selection(
    root: &Path,
    selection: &ReadsSelection,
    index: ReadsIndex,
    salmon: &str,
) -> Result<ReadsReferencePlan> {
    selection_name(selection, index == ReadsIndex::SingleCell)?;
    let (reference, files) = match &selection.reference {
        None => specification(root, selection.organism, index, salmon)?,
        Some(ReadsReferenceInput::Ensembl { species }) => ensembl(root, species, index, salmon)?,
        Some(input @ ReadsReferenceInput::Files { genome, .. }) => {
            let (origin, files) = custom::choose(input)?;
            let index = if genome.is_none() {
                ReadsIndex::Small
            } else {
                index
            };
            (from_files(root, origin, index, salmon), files)
        }
    };
    Ok(refresh(reference, files))
}

#[cfg(test)]
pub(super) fn planned(
    root: &Path,
    organism: ReadsOrganism,
    index: ReadsIndex,
    salmon: &str,
) -> ReadsReferencePlan {
    let (reference, files) = specification(root, organism, index, salmon).unwrap();
    refresh(reference, files)
}

pub(super) fn refresh(
    reference: ReadsReferenceUsed,
    mut files: Vec<ReadsReferenceFile>,
) -> ReadsReferencePlan {
    let at = Path::new(&reference.folder);
    let release = at.parent().expect("a reference release");
    let sources = release.join("sources");
    let managed = managed(release);
    for file in &mut files {
        file.ready = managed
            && sources.symlink_metadata().is_ok_and(|info| info.is_dir())
            && check_download(&sources.join(&file.name), file, &|| Ok(())).unwrap_or(false);
    }
    let index_ready = managed
        && receipt(at)
            .is_ok_and(|saved| saved.reference == reference && matches_receipt(at, &saved));
    let ready = index_ready && files.iter().all(|file| file.ready);
    let (build_bytes, build_seconds) = build_cost(&reference);
    let note = match reference.index {
        ReadsIndex::Small
            if files.iter().any(|file| file.input.is_some())
                && !files.iter().any(|file| file.role == Some(Role::Genome)) =>
        {
            "A transcripts-only reference uses the smaller index. Give Sandhill a genome FASTA to use the full index."
        }
        ReadsIndex::Small => {
            "The smaller index uses transcripts. Some look-alike genes may receive slightly more reads."
        }
        ReadsIndex::Full => {
            "The full index also uses the genome to identify reads from outside known transcripts."
        }
        ReadsIndex::SingleCell => {
            "The single-cell index includes exons and introns. Sandhill builds it once on this device."
        }
    };
    let missing = |is_local| {
        files
            .iter()
            .filter(|file| !file.ready && file.input.is_some() == is_local)
            .map(|file| file.bytes)
            .sum()
    };
    let build_bytes = if !reference.origin.is_gencode() && reference.index != ReadsIndex::Small {
        build_bytes.max(
            files
                .iter()
                .filter(|f| f.role == Some(Role::Genome))
                .map(|f| f.bytes.saturating_mul(20))
                .sum(),
        )
    } else {
        build_bytes
    };
    ReadsReferencePlan {
        reference,
        ready,
        download_bytes: missing(false),
        copy_bytes: missing(true),
        files,
        build_bytes: if index_ready { 0 } else { build_bytes },
        build_seconds: if index_ready { 0 } else { build_seconds },
        note: note.into(),
    }
}

fn build_cost(reference: &ReadsReferenceUsed) -> (u64, u64) {
    match (reference.organism, reference.index) {
        (ReadsOrganism::Human, ReadsIndex::Small) => (4_700_000_000, 11),
        (ReadsOrganism::Mouse, ReadsIndex::Small) => (3_000_000_000, 8),
        (ReadsOrganism::Other, ReadsIndex::Small) => (5_000_000_000, 20),
        // The full build also stages the uncompressed transcripts and genome
        // together for Salmon's single FASTA argument.
        (_, ReadsIndex::Full) => (26_000_000_000, 186),
        (_, ReadsIndex::SingleCell)
            if matches!(&reference.origin,
                ReadsReferenceOrigin::Ensembl { species, .. } if species == "danio_rerio") =>
        {
            // The four-thread Mac build used 6.12 GB in 2m 55s.
            (12_000_000_000, 300)
        }
        (_, ReadsIndex::SingleCell) => {
            let small = cells::small_builder(crate::system::memory().map(|memory| memory.total));
            (45_000_000_000, if small { 720 } else { 480 })
        }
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

fn sources(reference: &ReadsReferencePlan) -> Result<annotation::Inputs> {
    let (release, _) = parts(&reference.reference)?;
    let base = release.join("sources");
    let on_disk = |file: &ReadsReferenceFile| base.join(&file.name);
    if reference.reference.origin.is_gencode()
        && reference.reference.index != ReadsIndex::SingleCell
    {
        return Ok(annotation::Inputs {
            annotation: on_disk(
                reference
                    .files
                    .get(1)
                    .context("Missing annotation source.")?,
            ),
            genome: reference.files.get(2).map(on_disk),
            transcripts: vec![on_disk(
                reference
                    .files
                    .first()
                    .context("Missing transcript source.")?,
            )],
        });
    }
    let path_for = |role| {
        reference
            .files
            .iter()
            .find(|file| file.role == Some(role))
            .map(on_disk)
    };
    Ok(annotation::Inputs {
        annotation: path_for(Role::Annotation).context("Missing annotation source.")?,
        genome: path_for(Role::Genome),
        transcripts: reference
            .files
            .iter()
            .filter(|f| f.role == Some(Role::Transcripts))
            .map(on_disk)
            .collect(),
    })
}

pub(super) fn analysis_annotation(reference: &ReadsReferencePlan) -> Result<PathBuf> {
    if reference.reference.index == ReadsIndex::SingleCell {
        Ok(parts(&reference.reference)?
            .1
            .join(annotation_name(ReadsIndex::SingleCell)))
    } else if reference.reference.origin.is_gencode() {
        Ok(sources(reference)?.annotation)
    } else {
        Ok(parts(&reference.reference)?.1.join(annotation::ANNOTATION))
    }
}

#[derive(Serialize, Deserialize)]
struct Receipt {
    reference: ReadsReferenceUsed,
    built_on: String,
    index_identity: String,
    #[serde(default)]
    annotation_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    single_cell_tools: Vec<sandhill_proto::ReadsToolVersion>,
    bytes: u64,
    #[serde(default)]
    files: Vec<ReadsReferenceFile>,
}

#[derive(Clone, Serialize, Deserialize)]
struct SourceReceipt {
    reference: ReadsReferenceUsed,
    files: Vec<ReadsReferenceFile>,
}

fn note_sources(release: &Path, pins: &SourceReceipt) -> Result<()> {
    let path = release.join(SOURCE_RECEIPT);
    let new = serde_json::to_vec(pins)?;
    if fs::read(&path).as_deref().is_ok_and(|old| old == new) {
        return Ok(());
    }
    crate::files::write_atomic(&path, &new)
}

fn noted_sources(release: &Path) -> Option<SourceReceipt> {
    let pins: SourceReceipt =
        serde_json::from_slice(&fs::read(release.join(SOURCE_RECEIPT)).ok()?).ok()?;
    let root = release.parent()?;
    check_pins(root, &pins.reference, &pins.files).ok()?;
    (parts(&pins.reference).ok()?.0 == release).then_some(pins)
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
        && (saved.reference.origin.is_gencode() && saved.reference.index != ReadsIndex::SingleCell
            || saved.annotation_sha256.as_ref().is_some_and(|sha| {
                super::super::guided::file_sha256(
                    &folder.join(annotation_name(saved.reference.index)),
                )
                .as_ref()
                .is_ok_and(|actual| actual == sha)
            }))
}

fn annotation_name(index: ReadsIndex) -> &'static str {
    if index == ReadsIndex::SingleCell {
        "filtered.gtf.gz"
    } else {
        annotation::ANNOTATION
    }
}

fn file_size(path: &Path) -> Option<u64> {
    let meta = fs::symlink_metadata(path).ok()?;
    meta.is_file().then_some(meta.len())
}

fn managed(release: &Path) -> bool {
    fs::symlink_metadata(release).is_ok_and(|info| info.is_dir())
        && fs::read_to_string(release.join(MARKER))
            .is_ok_and(|text| matches!(text.as_str(), "GENCODE" | MANAGED_REFERENCE))
}

fn release_lock(release: &Path, wait: bool) -> io::Result<FileLock> {
    open_lock(&release.join(".build.lock"), wait, false).map(FileLock)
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
        fs::write(temporary.path().join(MARKER), MANAGED_REFERENCE)?;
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

enum Checksum {
    Md5(Md5),
    Sha256(Sha256),
}

impl Checksum {
    fn for_file(file: &ReadsReferenceFile) -> Self {
        if file.sha256.is_some() {
            Self::Sha256(Sha256::new())
        } else {
            Self::Md5(Md5::new())
        }
    }

    fn update(&mut self, bytes: &[u8]) {
        match self {
            Self::Md5(digest) => digest.update(bytes),
            Self::Sha256(digest) => digest.update(bytes),
        }
    }

    fn agrees(self, file: &ReadsReferenceFile) -> bool {
        match self {
            Self::Md5(digest) => hex(&digest.finalize()) == file.md5,
            Self::Sha256(digest) => file.sha256.as_deref() == Some(&hex(&digest.finalize())),
        }
    }
}

fn check_download(
    path: &Path,
    expected: &ReadsReferenceFile,
    check: &dyn Fn() -> Result<()>,
) -> Result<bool> {
    if file_size(path) != Some(expected.bytes) {
        return Ok(false);
    }
    let mut input = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)?;
    let mut digest = Checksum::for_file(expected);
    let mut buffer = vec![0; 512 * 1024];
    loop {
        check()?;
        let n = input.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        digest.update(&buffer[..n]);
    }
    Ok(digest.agrees(expected))
}

/// A published file this device couldn't download: it couldn't connect,
/// the download broke off, or what arrived failed its checksum. A copy
/// from This Mac helps with each.
#[derive(Debug)]
pub(super) struct DownloadFailed {
    pub(super) file: String,
    pub(super) provider: &'static str,
}

impl std::fmt::Display for DownloadFailed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Couldn't download {} from {}", self.file, self.provider)
    }
}

#[derive(Debug)]
pub(super) struct DownloadConnection {
    pub(super) host: String,
    pub(super) file: String,
    pub(super) problem: ConnectionProblem,
    pub(super) attempts: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ConnectionProblem {
    Refused,
    HostNotFound,
    TimedOut,
    Unreachable,
}

impl std::fmt::Display for DownloadConnection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let tries = if self.attempts == 1 { "try" } else { "tries" };
        write!(
            f,
            "Sandhill couldn't connect to {} after {} {tries} while downloading {}",
            self.host, self.attempts, self.file
        )?;
        match self.problem {
            ConnectionProblem::Refused => f.write_str(". The connection was refused"),
            ConnectionProblem::HostNotFound => {
                f.write_str(". The server couldn't find its address")
            }
            ConnectionProblem::TimedOut => f.write_str(". The connection timed out"),
            ConnectionProblem::Unreachable => Ok(()),
        }
    }
}

/// A failed download in one plain sentence, the same words the server's
/// failure uses: the connection's, else the download's with its cause.
pub(super) fn download_sentence(error: &anyhow::Error) -> String {
    match error.downcast_ref::<DownloadConnection>() {
        Some(connection) => format!("{connection}."),
        None => format!("{error:#}"),
    }
}

fn download_connection(
    file: &ReadsReferenceFile,
    attempts: u8,
    error: anyhow::Error,
) -> anyhow::Error {
    use ConnectionProblem as Problem;
    use io::ErrorKind as Io;

    // The response reader can wrap a ureq timeout in an io::Error.
    let request_error = error.downcast_ref::<ureq::Error>().or_else(|| {
        error
            .downcast_ref::<io::Error>()?
            .get_ref()?
            .downcast_ref::<ureq::Error>()
    });
    let problem = match request_error {
        Some(ureq::Error::HostNotFound) => Some(Problem::HostNotFound),
        Some(ureq::Error::Timeout(_)) => Some(Problem::TimedOut),
        Some(ureq::Error::ConnectionFailed) => Some(Problem::Unreachable),
        // ureq's resolver also passes through the standard library's
        // getaddrinfo error as an io::Error without a DNS error kind.
        Some(ureq::Error::Io(error))
            if error
                .to_string()
                .starts_with("failed to lookup address information:") =>
        {
            Some(Problem::HostNotFound)
        }
        _ => match download::connection_error(&error) {
            Some(Io::ConnectionRefused) => Some(Problem::Refused),
            Some(Io::TimedOut) => Some(Problem::TimedOut),
            Some(Io::HostUnreachable | Io::NetworkUnreachable) => Some(Problem::Unreachable),
            _ => None,
        },
    };
    let uri = file.url.parse::<ureq::http::Uri>();
    match (problem, uri.as_ref().ok().and_then(|uri| uri.host())) {
        (Some(problem), Some(host)) => error.context(DownloadConnection {
            host: host.to_owned(),
            file: file.name.clone(),
            problem,
            attempts,
        }),
        _ => error,
    }
}

fn retry_reference_download(
    mut attempt: impl FnMut(u8) -> Result<()>,
    mut pause: impl FnMut() -> Result<()>,
) -> Result<()> {
    let mut attempts = 1;
    loop {
        let Err(error) = attempt(attempts) else {
            return Ok(());
        };
        let limit = match download::connection_error(&error) {
            Some(io::ErrorKind::ConnectionRefused) => 3,
            Some(
                io::ErrorKind::UnexpectedEof
                | io::ErrorKind::ConnectionReset
                | io::ErrorKind::ConnectionAborted
                | io::ErrorKind::TimedOut,
            ) => 2,
            _ if download::http_busy(&error) => 2,
            _ => 1,
        };
        if attempts >= limit {
            return Err(error);
        }
        pause()?;
        attempts += 1;
    }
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
    let part = download_part(parent, file);
    let result = retry_reference_download(
        |attempts| {
            check()?;
            progress(0)?;
            let response = agent
                .get(&file.url)
                .call()
                .map_err(|error| download_connection(file, attempts, error.into()))?;
            let mut body = download::Body::open(response)?;
            let mut output = fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .mode(0o600)
                .custom_flags(libc::O_NOFOLLOW)
                .open(&part)?;
            let mut digest = Checksum::for_file(file);
            let mut buffer = vec![0; 512 * 1024];
            let mut last = Instant::now();
            loop {
                check()?;
                let n = body
                    .read(&mut buffer)
                    .map_err(|error| download_connection(file, attempts, error.into()))?;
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
                digest.agrees(file),
                "The download for {} doesn't match Sandhill's pinned checksum. Sandhill discarded it.",
                file.name
            );
            output.sync_all()?;
            fs::rename(&part, destination)?;
            progress(body.bytes)?;
            Ok(())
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
    let provider = if file.url.starts_with("https://umd.box.com/") {
        "the barcode list's host"
    } else if file.sha256.is_some() {
        "Ensembl"
    } else {
        "GENCODE"
    };
    result.with_context(|| DownloadFailed {
        file: file.name.clone(),
        provider,
    })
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
    ensure!(
        reference.reference.salmon_version
            == super::tools::index_version(reference.reference.index),
        "The reviewed reference uses a different tool version."
    );
    check_pins(root, &reference.reference, &reference.files)?;
    prepare_with(reference, salmon, threads, true, check, &mut progress)
}

fn check_pins(
    root: &Path,
    choice: &ReadsReferenceUsed,
    reviewed: &[ReadsReferenceFile],
) -> Result<()> {
    let expected = if let ReadsReferenceOrigin::Files { name, fingerprint } = &choice.origin {
        custom::validate_pins(name, fingerprint, reviewed)?;
        if choice.index == ReadsIndex::SingleCell {
            ensure!(
                reviewed.len() == 2 && reviewed[1].role == Some(Role::Genome),
                "{}",
                custom::CELL_INPUTS
            );
        } else {
            ensure!(
                choice.index == ReadsIndex::Small
                    || reviewed.iter().any(|file| file.role == Some(Role::Genome)),
                "A full index needs a genome FASTA."
            );
        }
        from_files(
            root,
            choice.origin.clone(),
            choice.index,
            &choice.salmon_version,
        )
    } else {
        let (expected, files) = official(root, choice)?;
        ensure!(
            same_files(&files, reviewed),
            "The reference pins have changed. Review the reference again."
        );
        expected
    };
    ensure!(
        expected == *choice,
        "The reference pins have changed. Review the reference again."
    );
    Ok(())
}

fn same_files(left: &[ReadsReferenceFile], right: &[ReadsReferenceFile]) -> bool {
    left.len() == right.len()
        && left.iter().zip(right).all(|(pin, saved)| {
            let mut saved = saved.clone();
            saved.ready = pin.ready;
            pin == &saved
        })
}

fn wait_for_release(release: &Path, check: &dyn Fn() -> Result<()>) -> Result<FileLock> {
    loop {
        check()?;
        match release_lock(release, false) {
            Ok(lock) => return Ok(lock),
            Err(err) if err.kind() == io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(250));
            }
            Err(err) => return Err(err.into()),
        }
    }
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
    let _building = wait_for_release(release, check)?;
    clean_while_locked(reference)?;
    if approved {
        ensure!(
            !reference.ready || at.is_dir(),
            "The reviewed reference has been removed."
        );
        if !at.is_dir() {
            note_sources(
                release,
                &SourceReceipt {
                    reference: reference.reference.clone(),
                    files: reference.files.clone(),
                },
            )?;
        }
    }
    let bulk_quick = reference.reference.index != ReadsIndex::SingleCell;
    fill_sources(reference, release, approved, bulk_quick, check, progress)?;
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
        let single_cell = reference.reference.index == ReadsIndex::SingleCell;
        let annotation_sha256 = if reference.reference.origin.is_gencode() && !single_cell {
            None
        } else {
            Some(super::super::guided::file_sha256(
                &build.join(annotation_name(reference.reference.index)),
            )?)
        };
        let saved = Receipt {
            reference: reference.reference.clone(),
            built_on: record::today(),
            index_identity: record::directory_identity(&index)
                .context("Couldn't identify the built index.")?,
            annotation_sha256,
            single_cell_tools: if single_cell {
                super::tools::cell_versions()
            } else {
                Vec::new()
            },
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

/// The release lock covers checking, downloading and publishing all sources.
fn fill_sources(
    reference: &ReadsReferencePlan,
    release: &Path,
    approved: bool,
    bulk_quick: bool,
    check: &dyn Fn() -> Result<()>,
    progress: &mut impl FnMut(Update) -> Result<()>,
) -> Result<()> {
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
    let total = missing.iter().map(|f| f.bytes).sum::<u64>();
    let needed = reference.build_bytes.saturating_add(total);
    if approved && needed > 0 {
        if bulk_quick {
            let disk = super::plan::disk_space(release, purpose(&reference.reference), needed)?;
            ensure!(
                disk.enough,
                failure::Reported(failure::reference_space(
                    release.parent().unwrap_or(release),
                    &disk,
                ))
            );
        } else {
            check_disk(release, &reference.reference, needed)?;
        }
    }
    let agent = download::agent();
    let mut done = 0;
    for file in missing {
        let destination = source.join(&file.name);
        let report = |bytes| {
            progress(Update::Download(ReadsTransfer {
                file: file.name.clone(),
                bytes: done + bytes,
                total_bytes: total,
            }))
        };
        let result = if file.input.is_some() {
            let part = download_part(&source, file);
            let result = custom::copy(file, &destination, &part, check, report);
            if result.is_err() && file_size(&part).is_some() {
                let _ = fs::remove_file(&part);
            }
            result
        } else {
            fetch(&agent, file, &destination, check, report)
        };
        result.map_err(|error| {
            if approved
                && error.chain().any(|cause| {
                    cause.downcast_ref::<io::Error>().is_some_and(|error| {
                        error.kind() == io::ErrorKind::PermissionDenied
                            || matches!(error.raw_os_error(), Some(libc::ENOSPC | libc::EDQUOT))
                    })
                })
            {
                let issue = if bulk_quick {
                    super::plan::disk_space(release, purpose(&reference.reference), needed)
                        .ok()
                        .filter(|disk| !disk.enough)
                        .map(|disk| {
                            failure::reference_space(release.parent().unwrap_or(release), &disk)
                        })
                } else {
                    None
                };
                return error.context(failure::Reported(issue.unwrap_or_else(|| {
                    failure::reference_folder(
                        &release.to_string_lossy(),
                        "Writing the reference file failed.",
                    )
                })));
            }
            if file.input.is_some() {
                let issue = failure::reference_input(&error.to_string());
                return error.context(failure::Reported(issue));
            }
            error
        })?;
        done += file.bytes;
    }
    Ok(())
}

fn fetch_sources(
    pins: SourceReceipt,
    names: Option<&[String]>,
    progress: &mut impl FnMut(Update) -> Result<()>,
) -> Result<()> {
    let (release, _) = parts(&pins.reference)?;
    make_release(release)?;
    progress(Update::Waiting)?;
    let check = || Ok(());
    let _building = wait_for_release(release, &check)?;
    note_sources(release, &pins)?;
    // This job needs only the source files. The receiving device builds the index.
    let plan = ReadsReferencePlan {
        reference: pins.reference,
        files: pins
            .files
            .into_iter()
            .filter(|file| names.is_none_or(|names| names.contains(&file.name)))
            .collect(),
        ready: false,
        download_bytes: 0,
        copy_bytes: 0,
        build_bytes: 0,
        build_seconds: 0,
        note: String::new(),
    };
    fill_sources(
        &plan,
        parts(&plan.reference)?.0,
        true,
        false,
        &check,
        progress,
    )
}

pub(super) fn purpose(reference: &ReadsReferenceUsed) -> &'static str {
    if reference.index == ReadsIndex::SingleCell {
        return match reference.origin {
            ReadsReferenceOrigin::Gencode => "Single-cell index and GENCODE reference",
            ReadsReferenceOrigin::Ensembl { .. } => "Single-cell index and Ensembl reference",
            ReadsReferenceOrigin::Files { .. } => "Single-cell index and reference files",
        };
    }
    match reference.origin {
        ReadsReferenceOrigin::Gencode => "GENCODE reference",
        ReadsReferenceOrigin::Ensembl { .. } => "Ensembl reference",
        ReadsReferenceOrigin::Files { .. } => "Reference files",
    }
}

fn check_disk(release: &Path, reference: &ReadsReferenceUsed, needed: u64) -> Result<()> {
    super::plan::check_disk(release, purpose(reference), needed).map_err(|error| {
        failure::Reported(failure::reference_folder(
            &release.to_string_lossy(),
            &error.to_string(),
        ))
        .into()
    })
}

fn build_index(
    reference: &ReadsReferencePlan,
    salmon: &Path,
    threads: u32,
    build: &Path,
    check: &dyn Fn() -> Result<()>,
) -> Result<()> {
    let inputs = sources(reference)?;
    if reference.reference.index == ReadsIndex::SingleCell {
        return cells::build(reference, &inputs, salmon, threads, build, check);
    }
    let gencode = reference.reference.origin.is_gencode();
    let transcript = if gencode {
        inputs.transcripts[0].clone()
    } else {
        annotation::prepare(&inputs, Some(build), check)
            .map_err(|err| failure::Reported(failure::reference_input(&format!("{err:#}"))))?;
        build.join(annotation::TRANSCRIPTS)
    };
    let index = build.join("index");
    let mut command = if cfg!(target_os = "linux") {
        let mut command = Command::new("nice");
        command.args(["-n", "10"]).arg(salmon);
        command
    } else {
        Command::new(salmon)
    };
    println!(
        "Building {} {} ({}) with {} threads.",
        reference.reference.origin.provider(),
        reference.reference.release,
        reference.reference.index.name(),
        threads
    );
    command.args(["--no-version-check", "index"]);
    let combined = if reference.reference.index == ReadsIndex::Full {
        let genome = inputs
            .genome
            .as_deref()
            .context("A full index needs a genome FASTA.")?;
        let fasta = build.join("transcripts-and-decoys.fa");
        let decoys = build.join("decoys.txt");
        write_decoy_reference(&transcript, genome, &fasta, &decoys, check)?;
        command.arg("--decoys").arg(decoys);
        Some(fasta)
    } else {
        None
    };
    command
        .arg("--threads")
        .arg(threads.to_string())
        .arg("--index")
        .arg(&index)
        .arg("--transcripts")
        .arg(combined.as_ref().unwrap_or(&transcript));
    if gencode {
        command.arg("--gencode");
    }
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
    if let Some(combined) = combined {
        fs::remove_file(combined)?;
    }
    if !gencode {
        fs::remove_file(transcript)?;
    }
    Ok(())
}

/// Salmon 1.x takes one FASTA. Put the transcript targets first, then the
/// genomic decoys, and list each decoy's name as the genome is copied.
fn write_decoy_reference(
    transcripts: &Path,
    genome: &Path,
    fasta: &Path,
    decoys: &Path,
    check: &dyn Fn() -> Result<()>,
) -> Result<()> {
    let mut fasta = io::BufWriter::new(File::create(fasta)?);
    let mut transcript = annotation::text(transcripts)?;
    loop {
        check()?;
        let bytes = transcript.fill_buf()?;
        if bytes.is_empty() {
            break;
        }
        fasta.write_all(bytes)?;
        let read = bytes.len();
        transcript.consume(read);
    }
    // The transcript FASTA may end without a newline.
    fasta.write_all(b"\n")?;
    let mut names = io::BufWriter::new(File::create(decoys)?);
    let mut genome = annotation::text(genome)?;
    let mut line = Vec::new();
    let mut copied = 0;
    while genome.read_until(b'\n', &mut line)? != 0 {
        if let Some(header) = line.strip_prefix(b">") {
            let id = header
                .split(u8::is_ascii_whitespace)
                .next()
                .unwrap_or_default();
            ensure!(!id.is_empty(), "The genome FASTA has an empty name.");
            names.write_all(id)?;
            names.write_all(b"\n")?;
        }
        fasta.write_all(&line)?;
        copied += line.len();
        if copied >= 128 * 1024 {
            check()?;
            copied = 0;
        }
        line.clear();
    }
    fasta.flush()?;
    names.flush()?;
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
        let part = download_part(&release.join("sources"), file);
        if fs::symlink_metadata(&part).is_ok_and(|meta| meta.is_file()) {
            fs::remove_file(part)?;
        }
    }
    Ok(())
}

fn download_part(source: &Path, file: &ReadsReferenceFile) -> PathBuf {
    source.join(format!(".{}.part", file.name))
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
    let mut barcode_lists = Vec::new();
    for root in all_roots(record)? {
        barcode_lists.extend(barcodes::stored(&root));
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
            let source = release.join("sources");
            if !pipeline::has_index(&release)
                && let Some(pins) = noted_sources(&release)
            {
                let shared = owned_sources(&release, &pins.reference, &pins.files)?;
                let source_bytes = source_bytes(&source, &shared);
                if source_bytes > 0 {
                    entries.push(ReadsReferenceEntry {
                        sources_only: true,
                        reference: pins.reference,
                        built_on: String::new(),
                        bytes: 0,
                        in_use: release_lock(&release, false).is_err(),
                        intact: pins
                            .files
                            .iter()
                            .all(|file| file_size(&source.join(&file.name)) == Some(file.bytes)),
                        source_bytes,
                        removable_bytes: source_bytes,
                        downloads_next_time: pins
                            .files
                            .iter()
                            .filter(|file| !file.url.is_empty())
                            .map(|file| file.bytes)
                            .sum(),
                        build_seconds: None,
                        analyses: Vec::new(),
                    });
                }
            }
            let shared = any
                .and_then(|saved| owned_sources(&release, &saved.reference, &saved.files).ok())
                .unwrap_or_default();
            let source_bytes = source_bytes(&source, &shared);
            // The checked downloads stay while any index of the release
            // exists, including an aligner index from a full pipeline.
            let aligner = fs::read_dir(&release)?
                .flatten()
                .any(|entry| pipeline::is_aligner(&entry.path()));
            let last = indexes.len() == 1 && !aligner;
            for (path, saved) in indexes {
                let in_use = usage_lock(&path, false).is_err();
                let intact = matches_receipt(&path, &saved);
                let bytes = bytes(&path).unwrap_or(saved.bytes);
                let downloads_next_time = saved
                    .files
                    .iter()
                    .filter(|file| {
                        !file.url.is_empty()
                            && (last || file_size(&source.join(&file.name)) != Some(file.bytes))
                    })
                    .map(|file| file.bytes)
                    .sum();
                let build_seconds = Some(build_cost(&saved.reference).1);
                entries.push(ReadsReferenceEntry {
                    reference: saved.reference,
                    sources_only: false,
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
        barcode_lists,
    })
}

pub(crate) fn remove_barcode_list(
    record: &Path,
    folder: &str,
    kit: sandhill_proto::ReadsKit,
) -> Result<ReadsReferences> {
    let root = Path::new(folder);
    ensure!(
        all_roots(record)?.contains(&root.to_path_buf()),
        "Choose a barcode list from a managed reference folder."
    );
    barcodes::remove(root, kit)?;
    list(record)
}

fn owned_sources(
    release: &Path,
    reference: &ReadsReferenceUsed,
    saved: &[ReadsReferenceFile],
) -> Result<Vec<ReadsReferenceFile>> {
    let source = release.join("sources");
    if !source.symlink_metadata().is_ok_and(|meta| meta.is_dir()) {
        return Ok(Vec::new());
    }
    let mut full = reference.clone();
    full.index = ReadsIndex::Full;
    let root = release.parent().context("The reference root has moved.")?;
    let mut files = official(root, &full)
        .ok()
        .filter(|(at, _)| {
            at.release == reference.release && parts(at).is_ok_and(|p| p.0 == release)
        })
        .map(|(_, files)| files)
        .unwrap_or_default();
    for file in saved {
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

fn source_bytes(source: &Path, files: &[ReadsReferenceFile]) -> u64 {
    files
        .iter()
        .map(|file| {
            file_size(&source.join(&file.name)).unwrap_or_default()
                + file_size(&transfer::partial(source, file)).unwrap_or_default()
                + file_size(&download_part(source, file)).unwrap_or_default()
        })
        .sum()
}

fn remove_sources(
    release: &Path,
    reference: &ReadsReferenceUsed,
    files: &[ReadsReferenceFile],
) -> Result<()> {
    let source = release.join("sources");
    for file in owned_sources(release, reference, files)? {
        for path in [
            source.join(&file.name),
            transfer::partial(&source, &file),
            download_part(&source, &file),
        ] {
            if file_size(&path).is_some() {
                fs::remove_file(path)?;
            }
        }
    }
    Ok(())
}

pub(crate) fn remove(record: &Path, reference: &ReadsReferenceUsed) -> Result<ReadsReferences> {
    let (release, at) = parts(reference)?;
    ensure!(
        release
            .parent()
            .is_some_and(|p| all_roots(record).is_ok_and(|roots| roots.contains(&p.to_path_buf())))
            && release.canonicalize()? == release
            && managed(release),
        "This is not a managed reference folder."
    );
    let _lease = usage_lock(at, false).context("A reads job is using this reference.")?;
    let _builder =
        release_lock(release, false).context("A reads job is preparing this reference.")?;
    if !at.exists()
        && let Some(pins) = noted_sources(release)
        && pins.reference == *reference
        && !pipeline::has_index(release)
    {
        let _sources = pipeline::sources_lease(release, false)
            .context("A full pipeline run is using this reference's files.")?;
        remove_sources(release, &pins.reference, &pins.files)?;
        return list(record);
    }
    ensure!(
        at.canonicalize()? == at,
        "This is not a managed reference folder."
    );
    let saved = receipt(at)?;
    ensure!(
        saved.reference == *reference && matches_receipt(at, &saved),
        "The reference has changed since Sandhill built it."
    );
    // Both index sizes and the full pipelines share the checked downloads.
    let last = !fs::read_dir(release)?.flatten().any(|entry| {
        let path = entry.path();
        path != at && (receipt(&path).is_ok() || pipeline::is_aligner(&path))
    });
    let _sources = if last {
        Some(
            pipeline::sources_lease(release, false)
                .context("A full pipeline run is using this reference's files.")?,
        )
    } else {
        None
    };
    fs::remove_dir_all(at)?;
    if last {
        remove_sources(release, reference, &saved.files)?;
    }
    list(record)
}

#[cfg(test)]
pub(super) mod tests;
