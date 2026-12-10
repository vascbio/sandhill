//! The full pipeline's use of a release folder: the genome FASTA and GTF
//! from the checked downloads, the build lock taken only for minutes, and
//! a shared lease on the downloads while a run uses them.

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use sandhill_proto::{
    ReadsIndex, ReadsReferenceFile, ReadsReferenceOrigin, ReadsReferencePlan,
    ReadsReferenceRole as Role, ReadsReferenceUsed, ReadsSelection,
};

use super::Update;

/// A kept STAR index's receipt, in its folder.
pub(in crate::quick::reads) const STAR_RECEIPT: &str = "star.json";
pub(in crate::quick::reads) const BWA_RECEIPT: &str = "bwa.json";
pub(in crate::quick::reads) const BOWTIE2_RECEIPT: &str = "bowtie2.json";

/// The release's files the pipeline aligns with.
#[derive(Debug, Clone)]
pub(in crate::quick::reads) struct Sources {
    /// The full index's reference choice: it pins the genome too.
    pub reference: ReadsReferencePlan,
    pub release: PathBuf,
    pub genome: ReadsReferenceFile,
    pub annotation: ReadsReferenceFile,
    pub gencode: bool,
}

impl Sources {
    pub(in crate::quick::reads) fn genome_path(&self) -> PathBuf {
        self.release.join("sources").join(&self.genome.name)
    }

    pub(in crate::quick::reads) fn annotation_path(&self) -> PathBuf {
        self.release.join("sources").join(&self.annotation.name)
    }

    /// Bytes still to download, and to copy from the person's own files.
    pub(in crate::quick::reads) fn missing(&self) -> (u64, u64) {
        let mut download = 0;
        let mut copy = 0;
        for file in [&self.genome, &self.annotation] {
            if !file.ready {
                if file.input.is_some() {
                    copy += file.bytes;
                } else {
                    download += file.bytes;
                }
            }
        }
        (download, copy)
    }
}

/// The genome FASTA and GTF of Your reads' reference, in the release
/// folder under `root`. A reference of transcripts only is refused: reads
/// are aligned to the genome.
pub(in crate::quick::reads) fn sources(root: &Path, selection: &ReadsSelection) -> Result<Sources> {
    let reference = super::plan_selection(
        root,
        selection,
        ReadsIndex::Full,
        &super::super::tools::salmon_version(),
    )?;
    from_plan(reference)
}

/// The same, for a reference the quick count already used (its release
/// folder may be under an earlier Change…).
pub(in crate::quick::reads) fn sources_for(used: &ReadsReferenceUsed) -> Result<Sources> {
    let (release, _) = super::parts(used)?;
    let root = release
        .parent()
        .context("The reference folder has moved.")?;
    let mut full = used.clone();
    full.index = ReadsIndex::Full;
    let (reference, files) = match &used.origin {
        ReadsReferenceOrigin::Files { .. } => {
            let noted = super::noted_sources(release)
                .map(|pins| pins.files)
                .or_else(|| {
                    fs::read_dir(release).ok()?.flatten().find_map(|entry| {
                        let saved = super::receipt(&entry.path()).ok()?;
                        (saved.reference.origin == used.origin).then_some(saved.files)
                    })
                })
                .context("Sandhill can't find this reference's files again.")?;
            full.folder = release
                .join(super::key(ReadsIndex::Full, &used.salmon_version))
                .to_string_lossy()
                .into_owned();
            (full, noted)
        }
        _ => super::official(root, &full)?,
    };
    from_plan(super::refresh(reference, files))
}

fn from_plan(reference: ReadsReferencePlan) -> Result<Sources> {
    let release = super::parts(&reference.reference)?.0.to_path_buf();
    let gencode = reference.reference.origin.is_gencode();
    let pick = |role: Role, at: usize| -> Option<ReadsReferenceFile> {
        if gencode {
            reference.files.get(at).cloned()
        } else {
            reference
                .files
                .iter()
                .find(|file| file.role == Some(role))
                .cloned()
        }
    };
    let genome = pick(Role::Genome, 2).context(
        "The full pipeline aligns reads to the genome. This reference has transcripts only; choose a genome FASTA too.",
    )?;
    let annotation = pick(Role::Annotation, 1).context("The reference has no GTF.")?;
    Ok(Sources {
        reference,
        release,
        genome,
        annotation,
        gencode,
    })
}

/// Downloads or copies the missing genome and GTF under the release's
/// build lock, held only for this.
pub(in crate::quick::reads) fn prepare(
    sources: &Sources,
    check: &dyn Fn() -> Result<()>,
    progress: &mut impl FnMut(Update) -> Result<()>,
) -> Result<()> {
    super::make_release(&sources.release)?;
    progress(Update::Waiting)?;
    let _building = super::wait_for_release(&sources.release, check)?;
    if !has_index(&sources.release) {
        super::note_sources(
            &sources.release,
            &super::SourceReceipt {
                reference: sources.reference.reference.clone(),
                files: sources.reference.files.clone(),
            },
        )?;
    }
    let plan = ReadsReferencePlan {
        files: vec![sources.annotation.clone(), sources.genome.clone()],
        build_bytes: 0,
        ..sources.reference.clone()
    };
    super::fill_sources(&plan, &sources.release, true, false, check, progress)
}

/// Runs `work` while holding the release's build lock, which also guards
/// Salmon builds and downloads: minutes, never through a run.
pub(in crate::quick::reads) fn with_release_lock<T>(
    release: &Path,
    check: &dyn Fn() -> Result<()>,
    work: impl FnOnce() -> Result<T>,
) -> Result<T> {
    let _building = super::wait_for_release(release, check)?;
    work()
}

/// A run's shared lease on the checked downloads; removing them takes it
/// alone, so Remove waits while a run reads them.
pub(in crate::quick::reads) fn sources_lease(release: &Path, shared: bool) -> io::Result<File> {
    super::open_lock(&release.join(".sources.lock"), shared, shared)
}

/// Whether a Salmon or STAR index of the release is still kept: the checked
/// downloads stay while any is.
pub(in crate::quick::reads) fn has_index(release: &Path) -> bool {
    fs::read_dir(release).is_ok_and(|entries| {
        entries.flatten().any(|entry| {
            let path = entry.path();
            super::receipt(&path).is_ok() || is_aligner(&path)
        })
    })
}

pub(in crate::quick::reads) fn is_aligner(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|meta| meta.is_dir())
        && [STAR_RECEIPT, BWA_RECEIPT, BOWTIE2_RECEIPT]
            .iter()
            .any(|file| path.join(file).is_file())
}

pub(in crate::quick::reads) fn managed(release: &Path) -> bool {
    super::managed(release)
}

pub(in crate::quick::reads) fn roots(record: &Path) -> Result<Vec<PathBuf>> {
    super::all_roots(record)
}

pub(in crate::quick::reads) fn lock(path: &Path, wait: bool, shared: bool) -> io::Result<File> {
    super::open_lock(path, wait, shared)
}

/// Removes the release's checked downloads when no index is left and no
/// run holds them.
pub(in crate::quick::reads) fn remove_unused_sources(release: &Path) -> Result<()> {
    if has_index(release) {
        return Ok(());
    }
    let Ok(_lease) = sources_lease(release, false) else {
        return Ok(());
    };
    if let Some(pins) = super::noted_sources(release) {
        super::remove_sources(release, &pins.reference, &pins.files)?;
    }
    Ok(())
}

/// For the review: the release folder must be Sandhill's, or not there yet.
pub(in crate::quick::reads) fn usable(release: &Path) -> Result<()> {
    ensure!(
        !release.exists() || super::managed(release),
        "The reference folder already exists and doesn't belong to Sandhill."
    );
    Ok(())
}
