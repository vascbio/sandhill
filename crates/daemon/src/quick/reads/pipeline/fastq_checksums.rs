//! FASTQ checksums for the full pipeline's report, read on the analysis device.

use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{self, Read, Seek, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use anyhow::Result;
use sandhill_proto::{FastqChecksumIssue as Issue, GuidedInput, GuidedInputRole, hex};
use serde::Serialize;
use sha2::{Digest, Sha256};

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
struct Stamp {
    bytes: u64,
    device: u64,
    inode: u64,
    modified: (i64, i64),
    changed: (i64, i64),
}

impl Stamp {
    fn read(meta: Metadata) -> Result<Self, Issue> {
        if !meta.is_file() {
            return Err(Issue::Unreadable);
        }
        Ok(Self {
            bytes: meta.len(),
            device: meta.dev(),
            inode: meta.ino(),
            modified: (meta.mtime(), meta.mtime_nsec()),
            changed: (meta.ctime(), meta.ctime_nsec()),
        })
    }
}

fn issue(error: io::Error) -> Issue {
    if error.kind() == io::ErrorKind::NotFound {
        Issue::Missing
    } else {
        Issue::Unreadable
    }
}

struct ReadFile {
    path: PathBuf,
    stamp: Stamp,
}

impl ReadFile {
    fn resolve(
        project: &Path,
        input: &GuidedInput,
        approved: &HashSet<&Path>,
    ) -> Result<Self, Issue> {
        let link = crate::quick::guided::input_link(project, input)
            .map_err(|_| Issue::Unreadable)?
            .ok_or(Issue::Missing)?;
        let path = link.canonicalize().map_err(issue)?;
        if !approved.contains(path.as_path()) {
            return Err(Issue::Changed);
        }
        let stamp = Stamp::read(fs::metadata(&path).map_err(issue)?)?;
        Ok(Self { path, stamp })
    }

    fn digest(&self, cache: &Path) -> Result<String, Issue> {
        let mut receipt = self.open_receipt(cache).ok();
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(&self.path)
            .map_err(issue)?;
        if Stamp::read(file.metadata().map_err(issue)?)? != self.stamp {
            return Err(Issue::Changed);
        }
        let saved = receipt.as_mut().and_then(|file| {
            let mut text = String::new();
            file.take(65).read_to_string(&mut text).ok()?;
            (text.len() == 64 && text.bytes().all(|byte| byte.is_ascii_hexdigit())).then_some(text)
        });
        let digest = match &saved {
            Some(text) => text.clone(),
            None => {
                let mut hash = Sha256::new();
                crate::quick::hash_reader(&mut hash, &file).map_err(issue)?;
                hex(&hash.finalize())
            }
        };
        if Stamp::read(file.metadata().map_err(issue)?)? != self.stamp
            || Stamp::read(fs::metadata(&self.path).map_err(issue)?)? != self.stamp
        {
            return Err(Issue::Changed);
        }
        if saved.is_none()
            && let Some(mut receipt) = receipt
        {
            // A partial receipt is ignored next time. Keep the file's lock
            // through the write so two runs of the same reads hash it once.
            let _ = receipt
                .rewind()
                .and_then(|()| receipt.write_all(digest.as_bytes()))
                .and_then(|()| receipt.set_len(digest.len() as u64));
        }
        Ok(digest)
    }

    fn open_receipt(&self, cache: &Path) -> Result<File> {
        let key = hex(&Sha256::digest(serde_json::to_vec(&self.stamp)?));
        let receipt = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(cache.join(key))?;
        receipt.lock()?;
        Ok(receipt)
    }
}

/// Runs alongside Nextflow. It can finish after a short run and leaves the
/// run and its report usable if a checksum cannot be read or saved.
pub(crate) fn record(project: &Path, state: &Path) -> Result<()> {
    let lock = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(project.join(super::CONTROL).join("fastq-checksums.lock"))?;
    lock.lock()?;
    let work = super::work(project)?;
    let approved: HashSet<&Path> = work
        .samples
        .iter()
        .flat_map(|sample| sample.lanes.iter().flatten())
        .filter(|path| !path.is_empty())
        .map(Path::new)
        .collect();
    let mut inputs = Vec::new();
    super::update_record(project, |analysis| {
        if let Some(reads) = &mut analysis.reads {
            let issues = reads
                .fastq_checksum_issues
                .get_or_insert_with(BTreeMap::new);
            for input in &mut analysis.inputs {
                if input.role == GuidedInputRole::Fastq {
                    issues.insert(input.file.clone(), Issue::Unfinished);
                    inputs.push(input.clone());
                }
            }
        }
        Ok(())
    })?;
    // Take the file dates before reading the first file so a later read
    // cannot silently pick up an edit made during this scan.
    let files: Vec<_> = inputs
        .iter()
        .map(|input| ReadFile::resolve(project, input, &approved))
        .collect();
    let cache = state.join("fastq-checksums");
    let _ = fs::create_dir(&cache);
    let mut results: BTreeMap<_, _> = inputs
        .into_iter()
        .zip(files)
        .map(|(input, file)| {
            let result = file.and_then(|file| {
                let digest = file.digest(&cache)?;
                Ok((file, digest))
            });
            (input.file, result)
        })
        .collect();
    super::update_record(project, |analysis| {
        let Some(issues) = analysis
            .reads
            .as_mut()
            .and_then(|reads| reads.fastq_checksum_issues.as_mut())
        else {
            return Ok(());
        };
        for input in &mut analysis.inputs {
            if input.role != GuidedInputRole::Fastq {
                continue;
            }
            let Some(result) = results.remove(&input.file) else {
                continue;
            };
            match result.and_then(|(file, digest)| {
                let current = ReadFile::resolve(project, input, &approved)?;
                if current.stamp != file.stamp || current.path != file.path {
                    return Err(Issue::Changed);
                }
                Ok((digest, file.stamp.bytes))
            }) {
                Ok((digest, bytes)) => {
                    input.sha256 = digest;
                    input.bytes = Some(bytes);
                    issues.remove(&input.file);
                }
                Err(issue) => {
                    input.sha256.clear();
                    issues.insert(input.file.clone(), issue);
                }
            }
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quick::guided;
    use crate::quick::reads::pipeline::{save_work, tests::standin, update_record};

    #[test]
    fn full_pipeline_fastq_checksums_reach_the_record_and_report() {
        let fixture = standin("success");
        let project = &fixture.project;
        record(project, fixture._dir.path()).unwrap();
        let analysis = guided::read(project).unwrap();
        let report = guided::report_text(&analysis, "2026-12-14");
        assert!(report.contains("| FASTQ file | SHA-256 |"));
        let inputs: Vec<_> = analysis
            .inputs
            .iter()
            .filter(|i| i.role == GuidedInputRole::Fastq)
            .collect();
        assert_eq!(inputs.len(), 7);
        for input in inputs {
            let path = project.join(&input.file);
            assert_eq!(input.sha256, guided::file_sha256(&path).unwrap());
            assert_eq!(input.bytes, Some(fs::metadata(&path).unwrap().len()));
            assert!(report.contains(&format!(" | {} |", input.sha256)));
        }
    }

    #[test]
    fn full_pipeline_fastq_checksums_reuse_a_file_until_it_changes() {
        let mut fixture = standin("success");
        let project = &fixture.project;
        let root = fixture._dir.path().canonicalize().unwrap();
        let analysis = guided::read(project).unwrap();
        let input = analysis
            .inputs
            .iter()
            .find(|i| i.role == GuidedInputRole::Fastq)
            .unwrap();
        let link = project.join(&input.file);
        let original = link.canonicalize().unwrap();
        let reads = root.join("test.fastq.gz");
        fs::copy(&original, &reads).unwrap();
        let replacement = project.join("data/reads/test-link");
        std::os::unix::fs::symlink(&reads, &replacement).unwrap();
        fs::rename(&replacement, &link).unwrap();
        for path in fixture
            .work
            .samples
            .iter_mut()
            .flat_map(|s| s.lanes.iter_mut().flatten())
        {
            if Path::new(path) == original {
                *path = reads.to_str().unwrap().into();
            }
        }
        save_work(project, &fixture.work).unwrap();
        let cache = root.join("fastq-checksums");
        let recorded = || {
            let analysis = guided::read(project).unwrap();
            analysis
                .inputs
                .into_iter()
                .find(|i| i.file == input.file)
                .unwrap()
                .sha256
        };
        record(project, &root).unwrap();
        let before = recorded();
        let receipts = fs::read_dir(&cache).unwrap().count();
        let receipt = fs::read_dir(&cache)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .find(|file| fs::read_to_string(file).unwrap() == before)
            .unwrap();
        let metadata = fs::metadata(&receipt).unwrap();
        record(project, &root).unwrap();
        assert_eq!(recorded(), before);
        assert!(
            Stamp::read(fs::metadata(receipt).unwrap()).unwrap() == Stamp::read(metadata).unwrap()
        );
        assert_eq!(fs::read_dir(&cache).unwrap().count(), receipts);

        // Change bytes while keeping the size, exercising the date check.
        let mut changed = fs::read(&reads).unwrap();
        let last = changed.last_mut().unwrap();
        *last ^= 1;
        fs::write(&reads, changed).unwrap();
        File::open(&reads)
            .unwrap()
            .set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(1))
            .unwrap();
        record(project, &root).unwrap();
        assert_ne!(recorded(), before);
        assert_eq!(recorded(), guided::file_sha256(&reads).unwrap());
        assert_eq!(fs::read_dir(&cache).unwrap().count(), receipts + 1);

        fs::rename(&reads, root.join("moved.fastq.gz")).unwrap();
        record(project, &root).unwrap();
        assert!(recorded().is_empty());
        let report = guided::report_text(&guided::read(project).unwrap(), "2026-12-14");
        assert!(report.contains("not computed: file moved or was removed"));

        // A missing digest with no recorded error still has an explanation.
        update_record(project, |analysis| {
            analysis
                .reads
                .as_mut()
                .unwrap()
                .fastq_checksum_issues
                .as_mut()
                .unwrap()
                .clear();
            Ok(())
        })
        .unwrap();
        let report = guided::report_text(&guided::read(project).unwrap(), "2026-12-14");
        assert!(report.contains("not computed: no checksum was recorded for this run"));
    }
}
