//! File access for clients. The app edits notebooks through the daemon so the
//! same code works whether the files are on the Mac or on a server.

use std::fs::{self, File, Metadata, Permissions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::{Context, Result, bail};
use sandhill_proto::{
    CONFLICT_ERROR, DirEntry, EntryKind, FileStat, FileText, FileWritten, GUIDED_RECORD, LinkedFile,
};

/// Notebooks bigger than this are almost certainly a mistake to open as text.
const MAX_READ: u64 = 256 * 1024 * 1024;

/// Expands a leading `~` and requires an absolute path.
pub fn resolve(path: &str) -> Result<PathBuf> {
    let expanded = match path.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => {
            let home = std::env::var_os("HOME").context("HOME is not set")?;
            PathBuf::from(home).join(rest.trim_start_matches('/'))
        }
        _ => PathBuf::from(path),
    };
    if !expanded.is_absolute() {
        bail!("{path} is not an absolute path");
    }
    Ok(expanded)
}

pub fn read_text(path: &str) -> Result<FileText> {
    read_text_bounded(path, MAX_READ)
}

/// Read through one file descriptor, never allocating/reading an unbounded
/// replacement after a separate metadata check. The extra byte detects growth
/// across the limit without returning a truncated, apparently editable file.
pub fn read_text_bounded(path: &str, max_bytes: u64) -> Result<FileText> {
    let resolved = resolve(path)?;
    let file = std::fs::File::open(&resolved)
        .with_context(|| format!("cannot open {}", resolved.display()))?;
    let limit = max_bytes.min(MAX_READ);
    read_open_text(file, &resolved, limit)
}

fn read_open_text(mut file: std::fs::File, resolved: &Path, limit: u64) -> Result<FileText> {
    let meta = file.metadata()?;
    if !meta.is_file() {
        bail!("{} is not a regular file", resolved.display());
    }
    if meta.len() > limit {
        bail!(
            "{} is too large to open as text ({} bytes; limit {limit} bytes)",
            resolved.display(),
            meta.len()
        );
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    (&mut file).take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        bail!(
            "{} grew beyond the text limit ({limit} bytes)",
            resolved.display()
        );
    }
    let after = file.metadata()?;
    if meta.len() != after.len() || meta.modified().ok() != after.modified().ok() {
        bail!(
            "{} changed while it was being read; try again",
            resolved.display()
        );
    }
    let text = String::from_utf8(bytes)
        .map_err(|_| anyhow::anyhow!("{} is not a UTF-8 text file", resolved.display()))?;
    Ok(FileText {
        path: resolved.to_string_lossy().into_owned(),
        text,
        mtime_ms: mtime_ms(&after),
    })
}

/// Writes through a temporary file and a rename, so readers never see a
/// half-written notebook and a crash leaves the old version intact.
pub fn write_text(path: &str, text: &str, expected_mtime_ms: Option<i64>) -> Result<FileWritten> {
    write_bytes(path, text.as_bytes(), expected_mtime_ms)
}

/// Like [`write_text`], for any bytes (a saved plot).
pub fn write_bytes(
    path: &str,
    bytes: &[u8],
    expected_mtime_ms: Option<i64>,
) -> Result<FileWritten> {
    write_with(path, expected_mtime_ms, |file| Ok(file.write_all(bytes)?))
}

/// Like [`write_text`], with the contents written by `write`.
pub fn write_with(
    path: &str,
    expected_mtime_ms: Option<i64>,
    write: impl FnOnce(&mut std::fs::File) -> Result<()>,
) -> Result<FileWritten> {
    SaveTarget {
        path,
        expected_mtime_ms,
        original: None,
    }
    .write(write)
}

pub(crate) struct SaveTarget<'a> {
    pub path: &'a str,
    pub expected_mtime_ms: Option<i64>,
    /// The original the user explicitly approved.
    pub original: Option<&'a str>,
}

impl SaveTarget<'_> {
    pub(crate) fn write_bytes(&self, bytes: &[u8]) -> Result<FileWritten> {
        self.write(|file| Ok(file.write_all(bytes)?))
    }

    pub(crate) fn write(&self, write: impl FnOnce(&mut File) -> Result<()>) -> Result<FileWritten> {
        let resolved = resolve(self.path)?;
        let (target, existing) = self.destination(&resolved)?;
        if existing.is_none()
            && let Some(dir) = target.parent()
        {
            fs::create_dir_all(dir)
                .with_context(|| format!("cannot make the folder {}", dir.display()))?;
        }
        write_atomic_checked(&target, write, || {
            let (latest_target, latest) = self.destination(&resolved)?;
            if target != latest_target
                || self.original.is_some() && !same_file(existing.as_ref(), latest.as_ref())
            {
                return Err(changed_on_disk(&resolved));
            }
            Ok(())
        })?;
        Ok(FileWritten {
            path: resolved.to_string_lossy().into_owned(),
            mtime_ms: mtime_ms(&fs::metadata(target)?),
            earlier: None,
        })
    }

    fn destination(&self, path: &Path) -> Result<(PathBuf, Option<Metadata>)> {
        let entry = save_metadata(path)?;
        let linked =
            entry.as_ref().is_some_and(|meta| meta.is_symlink()) || linked_analysis_folder(path)?;
        let (target, meta) = match (linked, self.original) {
            (false, None) => (path.to_path_buf(), entry),
            (false, Some(_)) => return Err(changed_on_disk(path)),
            (true, expected) => {
                let target = path.canonicalize().with_context(|| {
                    format!(
                        "{} links to an original that could not be opened",
                        path.display()
                    )
                })?;
                let original = target
                    .to_str()
                    .context("the original's path is not UTF-8")?;
                let meta = save_metadata(&target)?
                    .filter(Metadata::is_file)
                    .with_context(|| {
                        format!("{} does not link to a regular file", path.display())
                    })?;
                match expected {
                    None => {
                        return Err(LinkedFile {
                            original: original.into(),
                        }
                        .into());
                    }
                    Some(expected) if expected != original => return Err(changed_on_disk(path)),
                    Some(_) => (target, Some(meta)),
                }
            }
        };
        if let (Some(expected), Some(meta)) = (self.expected_mtime_ms, &meta)
            && mtime_ms(meta) != expected
        {
            return Err(changed_on_disk(path));
        }
        Ok((target, meta))
    }
}

fn changed_on_disk(path: &Path) -> anyhow::Error {
    anyhow::anyhow!(
        "{CONFLICT_ERROR} {} changed on disk since it was opened",
        path.display()
    )
}

fn save_metadata(path: &Path) -> Result<Option<Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(meta) => Ok(Some(meta)),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err).with_context(|| format!("cannot inspect {}", path.display())),
    }
}

fn same_file(before: Option<&Metadata>, after: Option<&Metadata>) -> bool {
    before.zip(after).is_some_and(|(a, b)| {
        a.dev() == b.dev() && a.ino() == b.ino() && a.modified().ok() == b.modified().ok()
    })
}

/// Matrices and other inputs can be linked as a whole folder inside data/.
fn linked_analysis_folder(path: &Path) -> Result<bool> {
    for data in path.ancestors().skip(1).filter(|folder| {
        folder
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case("data"))
    }) {
        if data
            .parent()
            .is_some_and(|project| project.join(GUIDED_RECORD).is_file())
        {
            for folder in path
                .ancestors()
                .skip(1)
                .take_while(|folder| folder.starts_with(data))
            {
                if save_metadata(folder)?.is_some_and(|meta| meta.is_symlink()) {
                    return Ok(true);
                }
            }
        }
    }
    Ok(false)
}

pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    write_atomic_with(path, |file| Ok(file.write_all(bytes)?))
}

fn write_atomic_with(
    path: &Path,
    write: impl FnOnce(&mut std::fs::File) -> Result<()>,
) -> Result<()> {
    write_atomic_checked(path, write, || Ok(()))
}

fn write_atomic_checked(
    path: &Path,
    write: impl FnOnce(&mut File) -> Result<()>,
    before_publish: impl FnOnce() -> Result<()>,
) -> Result<()> {
    let dir = path
        .parent()
        .with_context(|| format!("{} has no parent directory", path.display()))?;
    if path.file_name().is_none() {
        bail!("{} is not a file path", path.display());
    }
    let dir = if dir.as_os_str().is_empty() {
        Path::new(".")
    } else {
        dir
    };
    let mut temp =
        temporary_file(dir).with_context(|| format!("cannot write in {}", dir.display()))?;
    let file: &mut File = temp.as_file_mut();
    write(file)?;
    // Keep the permissions of the file being replaced.
    if let Ok(meta) = std::fs::metadata(path) {
        file.set_permissions(meta.permissions())?;
    }
    file.sync_all()?;
    before_publish()?;
    temp.persist(path)?;
    Ok(())
}

/// A short, exclusive name alongside the destination so it can be renamed
/// into place. New files get the same permissions as a regular file creation.
pub(crate) fn temporary_file(dir: &Path) -> io::Result<tempfile::NamedTempFile> {
    tempfile::Builder::new()
        .prefix(".sandhill-")
        .suffix(".tmp")
        .permissions(Permissions::from_mode(0o666))
        .tempfile_in(dir)
}

/// Publishes the contents of a file after the chooser's Save or Replace.
/// The folder must already exist. A failed write leaves the target intact.
pub(crate) fn save_chosen(
    path: &Path,
    replace_mtime_ms: Option<i64>,
    write: impl FnOnce(&mut File) -> Result<()>,
) -> Result<FileWritten> {
    let parent = path
        .parent()
        .context("the file needs a containing folder")?;
    let target = SaveTarget {
        path: path.to_str().context("the save path is not UTF-8")?,
        expected_mtime_ms: replace_mtime_ms,
        original: None,
    };
    let existing = if replace_mtime_ms.is_some() {
        let (_, entry) = target.destination(path)?;
        Some(
            entry
                .filter(Metadata::is_file)
                .ok_or_else(|| changed_on_disk(path))?,
        )
    } else {
        if save_metadata(path)?.is_some() {
            return Err(crate::fileops::exists(path));
        }
        None
    };
    let mut temp =
        temporary_file(parent).with_context(|| format!("cannot write in {}", parent.display()))?;
    write(temp.as_file_mut())?;
    if let Some(existing) = existing {
        temp.as_file().set_permissions(existing.permissions())?;
        temp.as_file().sync_all()?;
        let (_, latest) = target.destination(path)?;
        if !same_file(Some(&existing), latest.as_ref()) {
            return Err(changed_on_disk(path));
        }
        temp.persist(path)?;
    } else {
        temp.as_file().sync_all()?;
        temp.persist_noclobber(path).map_err(|err| {
            if err.error.kind() == io::ErrorKind::AlreadyExists {
                crate::fileops::exists(path)
            } else {
                err.error.into()
            }
        })?;
    }
    crate::fileops::written(path)
}

pub(crate) fn save_file_copy(
    from: &str,
    to: &str,
    replace_mtime_ms: Option<i64>,
) -> Result<FileWritten> {
    let from = resolve(from)?;
    let to = resolve(to)?;
    anyhow::ensure!(
        fs::metadata(&from)?.is_file(),
        "{} isn't a regular file",
        from.display()
    );
    let mut source = File::open(&from)?;
    save_chosen(&to, replace_mtime_ms, |output| {
        io::copy(&mut source, output)?;
        Ok(())
    })
}

/// Modification times, for noticing changes made outside the app; with
/// `pixels`, the size of each file that is a picture too.
pub fn stat(paths: &[String], pixels: bool) -> Vec<FileStat> {
    paths
        .iter()
        .map(|path| {
            let at = resolve(path).ok();
            let meta = at.as_ref().and_then(|p| std::fs::metadata(p).ok());
            // Nothing but a regular file: opening a pipe would wait.
            let file = meta.as_ref().filter(|m| pixels && m.is_file());
            let file = file.and_then(|_| File::open(at?).ok());
            FileStat {
                path: path.clone(),
                mtime_ms: meta.as_ref().map(mtime_ms),
                size: meta.as_ref().map_or(0, |m| m.len()),
                directory_revision: meta.as_ref().filter(|m| m.is_dir()).map(|m| {
                    // A replacement can have the same size and modification
                    // time. Keep the identity and the full timestamps.
                    format!(
                        "{}:{}:{}:{}:{}:{}",
                        m.dev(),
                        m.ino(),
                        m.mtime(),
                        m.mtime_nsec(),
                        m.ctime(),
                        m.ctime_nsec()
                    )
                }),
                pixels: file.and_then(crate::pixels::of_file),
            }
        })
        .collect()
}

/// With `sizes`, a folder's size is the sum of the files in it; with
/// `marks`, a folder says whether it holds `.git` or `.sandhill`.
pub fn list_dir(path: &str, sizes: bool, marks: bool) -> Result<Vec<DirEntry>> {
    let resolved = resolve(path)?;
    let mut entries = Vec::new();
    let mut budget = crate::fileops::SizeBudget::default();
    for entry in std::fs::read_dir(&resolved)
        .with_context(|| format!("cannot list {}", resolved.display()))?
    {
        let entry = entry?;
        // Follow symlinks so a linked data directory shows as a directory.
        let Ok(meta) = std::fs::metadata(entry.path()) else {
            continue;
        };
        let kind = if meta.is_dir() {
            EntryKind::Dir
        } else if meta.is_file() {
            EntryKind::File
        } else {
            EntryKind::Other
        };
        let size = if sizes && kind == EntryKind::Dir {
            crate::fileops::dir_size(&entry.path(), &mut budget)
        } else {
            meta.len()
        };
        let holds =
            |name: &str| marks && kind == EntryKind::Dir && entry.path().join(name).exists();
        entries.push(DirEntry {
            name: entry.file_name().to_string_lossy().into_owned(),
            kind,
            size,
            mtime_ms: mtime_ms(&meta),
            git: holds(".git"),
            sandhill: holds(".sandhill"),
        });
    }
    entries.sort_by(|a, b| {
        (b.kind == EntryKind::Dir)
            .cmp(&(a.kind == EntryKind::Dir))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(entries)
}

pub(crate) fn mtime_ms(meta: &std::fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quick::test_common as common;

    fn path_in(dir: &Path, name: &str) -> String {
        dir.join(name).to_string_lossy().into_owned()
    }

    #[test]
    fn write_then_read_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let path = path_in(dir.path(), "a.qmd");
        let written = write_text(&path, "# hi\n", None).unwrap();
        let read = read_text(&path).unwrap();
        assert_eq!(read.text, "# hi\n");
        assert_eq!(read.mtime_ms, written.mtime_ms);
    }

    #[test]
    fn overlapping_saves_publish_only_complete_versions() {
        let dir = common::tempdir().unwrap();
        let path = dir.path().join("TP53.tsv");
        write_atomic_with(&path, |first| {
            first.write_all(b"TP53\t")?;
            write_atomic(&path, b"GAPDH\t2\n")?;
            first.write_all(b"1\n")?;
            assert_eq!(std::fs::read(&path)?, b"GAPDH\t2\n");
            Ok(())
        })
        .unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"TP53\t1\n");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn saves_a_name_at_the_filesystem_limit() {
        let dir = common::tempdir().unwrap();
        let path = path_in(dir.path(), &format!("TP53{}.tsv", "a".repeat(247)));
        // The filesystem accepts the final name itself.
        std::fs::write(&path, "TP53\t1\n").unwrap();
        write_text(&path, "TP53\t2\n", None).unwrap();
        assert_eq!(read_text(&path).unwrap().text, "TP53\t2\n");
    }

    #[test]
    fn saving_a_linked_analysis_input_preserves_the_link() {
        let dir = common::tempdir().unwrap();
        let data = dir.path().join("analysis/data");
        std::fs::create_dir_all(&data).unwrap();
        let original = dir.path().join("TP53.tsv");
        std::fs::write(&original, b"TP53\t1\n").unwrap();
        let linked = data.join("TP53.tsv");
        std::os::unix::fs::symlink(&original, &linked).unwrap();

        let path = linked.to_str().unwrap();
        let opened = read_text(path).unwrap();
        let error = write_text(path, "TP53\t2\n", Some(opened.mtime_ms)).unwrap_err();
        let needs_confirmation = error.downcast::<LinkedFile>().unwrap();
        assert_eq!(
            Path::new(&needs_confirmation.original),
            original.canonicalize().unwrap()
        );
        assert_eq!(fs::read_link(&linked).unwrap(), original);
        assert_eq!(fs::read_to_string(&original).unwrap(), "TP53\t1\n");

        let written = SaveTarget {
            path,
            expected_mtime_ms: Some(opened.mtime_ms),
            original: Some(&needs_confirmation.original),
        }
        .write_bytes(b"TP53\t2\n")
        .unwrap();
        assert_eq!(written.path, path);
        assert_eq!(fs::read_link(&linked).unwrap(), original);
        assert_eq!(fs::read_to_string(&original).unwrap(), "TP53\t2\n");
    }

    #[test]
    fn a_linked_input_folder_also_needs_confirmation() {
        let tmp = common::tempdir().unwrap();
        let sources = tmp.path().join("originals");
        let project = tmp.path().join("analysis");
        fs::create_dir(&sources).unwrap();
        fs::create_dir_all(project.join("data")).unwrap();
        fs::create_dir_all(project.join(".sandhill")).unwrap();
        fs::write(project.join(GUIDED_RECORD), "{}").unwrap();
        let original = sources.join("GAPDH.tsv");
        fs::write(&original, b"GAPDH\t1\n").unwrap();
        let linked_folder = project.join("data/matrix");
        std::os::unix::fs::symlink(&sources, &linked_folder).unwrap();
        let link_file = linked_folder.join("GAPDH.tsv");
        let err = write_text(link_file.to_str().unwrap(), "GAPDH\t2\n", None).unwrap_err();
        let needs_confirmation = err.downcast::<LinkedFile>().unwrap();
        assert_eq!(
            Path::new(&needs_confirmation.original),
            original.canonicalize().unwrap()
        );
        assert_eq!(fs::read(&original).unwrap(), b"GAPDH\t1\n");
    }

    #[test]
    fn a_new_file_gets_its_folder() {
        let dir = tempfile::tempdir().unwrap();
        let path = path_in(dir.path(), "figures/umap.png");
        write_bytes(&path, &[0x89, b'P', b'N', b'G'], None).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), [0x89, b'P', b'N', b'G']);
    }

    #[test]
    fn stale_writes_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = path_in(dir.path(), "a.qmd");
        let first = write_text(&path, "one", None).unwrap();
        let err = write_text(&path, "two", Some(first.mtime_ms - 1000)).unwrap_err();
        assert!(err.to_string().starts_with(CONFLICT_ERROR), "{err}");
        assert_eq!(read_text(&path).unwrap().text, "one");
        write_text(&path, "two", Some(first.mtime_ms)).unwrap();
        assert_eq!(read_text(&path).unwrap().text, "two");
    }

    #[test]
    fn lists_directories_first() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("b.ipynb"), "{}").unwrap();
        std::fs::write(dir.path().join("A.qmd"), "").unwrap();
        std::fs::create_dir(dir.path().join("zdata")).unwrap();
        let names: Vec<_> = list_dir(&dir.path().to_string_lossy(), false, false)
            .unwrap()
            .into_iter()
            .map(|e| e.name)
            .collect();
        assert_eq!(names, ["zdata", "A.qmd", "b.ipynb"]);
    }

    #[test]
    fn relative_paths_are_rejected() {
        assert!(resolve("notes.qmd").is_err());
        assert!(resolve("~/notes.qmd").unwrap().is_absolute());
    }

    #[test]
    fn binary_files_are_not_text() {
        let dir = tempfile::tempdir().unwrap();
        let path = path_in(dir.path(), "x.bin");
        std::fs::write(&path, [0xff, 0xfe, 0x00]).unwrap();
        assert!(read_text(&path).is_err());
    }
    #[test]
    fn bounded_text_read_accepts_exact_limit_and_refuses_one_more_byte() {
        let dir = tempfile::tempdir().unwrap();
        let path = path_in(dir.path(), "boundary.csv");
        let exact = "x".repeat(5_000_000);
        std::fs::write(&path, &exact).unwrap();
        let read = read_text_bounded(&path, 5_000_000).unwrap();
        assert_eq!(read.text, exact);
        std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap()
            .write_all(b"\n")
            .unwrap();
        assert!(
            read_text_bounded(&path, 5_000_000)
                .unwrap_err()
                .to_string()
                .contains("too large")
        );
        assert!(read_text_bounded(&path, u64::MAX).is_ok());
    }

    #[test]
    fn bounded_text_read_preserves_raw_delimited_bytes_and_mtime() {
        let dir = tempfile::tempdir().unwrap();
        let path = path_in(dir.path(), "quoted.tsv");
        let text = "\u{feff}name\tvalue\r\n\"雪\t\"\"ice\"\"\"\t\"two\nlines\"\r\n\t\r\n";
        let written = write_text(&path, text, None).unwrap();
        let read = read_text_bounded(&path, text.len() as u64).unwrap();
        assert_eq!(read.text, text);
        assert_eq!(read.mtime_ms, written.mtime_ms);
        assert!(read_text_bounded(&path, text.len() as u64 - 1).is_err());
        assert!(read_text_bounded(&path, 0).is_err());
    }
    #[test]
    fn bounded_read_uses_metadata_from_the_open_descriptor() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("replaced.csv");
        std::fs::write(&path, b"a,b\r\n1,2\r\n").unwrap();
        let opened = std::fs::File::open(&path).unwrap();
        let replacement = dir.path().join("replacement.csv");
        std::fs::write(&replacement, b"oversized replacement").unwrap();
        std::fs::rename(&replacement, &path).unwrap();
        // A path replacement must not swap in different bytes between the
        // descriptor's size check and read. The next open sees the new file.
        assert_eq!(
            read_open_text(opened, &path, 10).unwrap().text,
            "a,b\r\n1,2\r\n"
        );
        assert!(read_text_bounded(&path.to_string_lossy(), 10).is_err());
    }
}
