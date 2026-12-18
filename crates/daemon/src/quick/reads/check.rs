//! Check the beginning of each unfinished library against the reviewed index.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result};
use flate2::read::MultiGzDecoder;
use md5::{Digest, Md5};
use sandhill_proto::{
    ReadsAction, ReadsCheckedSample, ReadsChecksumList, ReadsFailure, ReadsFailureKind,
    ReadsReferenceUsed, ReadsStage,
};

use super::{Sample, failure, summary};

pub(super) const LIMIT: u64 = 1_000_000;

#[derive(Debug)]
enum FastqError {
    Format,
    Incomplete,
    Read(io::Error),
}

#[derive(Default)]
pub(super) struct Record([Vec<u8>; 4]);

impl Record {
    fn read(&mut self, reader: &mut dyn BufRead) -> std::result::Result<bool, FastqError> {
        for (i, field) in self.0.iter_mut().enumerate() {
            field.clear();
            // One million bytes is already much larger than a short read.
            let n = reader
                .take(1 << 20)
                .read_until(b'\n', field)
                .map_err(FastqError::Read)?;
            if n == 0 {
                return if i == 0 {
                    Ok(false)
                } else {
                    Err(FastqError::Incomplete)
                };
            }
            if field.pop() != Some(b'\n') {
                return Err(FastqError::Incomplete);
            }
            if field.last() == Some(&b'\r') {
                field.pop();
            }
            if i == 0 && (field.first() != Some(&b'@') || field.len() < 2) {
                return Err(FastqError::Format);
            }
        }
        let [_, bases, plus, quality] = &self.0;
        if plus.first() != Some(&b'+') || bases.is_empty() || bases.len() != quality.len() {
            return Err(FastqError::Incomplete);
        }
        Ok(true)
    }

    fn id(&self) -> &[u8] {
        let name = self.0[0]
            .split(|b| b.is_ascii_whitespace())
            .next()
            .unwrap_or_default();
        name.strip_suffix(b"/1")
            .or_else(|| name.strip_suffix(b"/2"))
            .unwrap_or(name)
    }

    pub(super) fn bases(&self) -> &[u8] {
        &self.0[1]
    }

    fn write(&self, output: &mut impl Write) -> io::Result<()> {
        for field in &self.0 {
            output.write_all(field)?;
            output.write_all(b"\n")?;
        }
        Ok(())
    }
}

/// The first read's length in a FASTQ file (gzipped or not), for
/// Experiment design's comparison of the reads with the plan; none when
/// it can't be read.
pub(super) fn first_read_length(path: &Path) -> Option<u32> {
    let mut reader = input(path).ok()?;
    let mut record = Record::default();
    if !record.read(&mut reader).ok()? {
        return None;
    }
    u32::try_from(record.bases().len()).ok()
}

/// How many reads [`read_length`] looks at.
pub(super) const READ_LENGTH_READS: usize = 200;

/// A file's read length: the longest of its first reads, so a trimmed read
/// at its start doesn't make the whole library look too short for BWA
/// (ChIP-seq's Q1007 untick).
pub(crate) fn read_length(path: &Path) -> Option<u32> {
    longest_read(&mut input(path).ok()?, READ_LENGTH_READS)
}

/// The longest of the first `reads` records, until one can't be read.
fn longest_read(reader: &mut dyn BufRead, reads: usize) -> Option<u32> {
    let mut record = Record::default();
    let mut longest = None;
    for _ in 0..reads {
        if !matches!(record.read(reader), Ok(true)) {
            break;
        }
        let length = u32::try_from(record.bases().len()).ok()?;
        longest = Some(longest.map_or(length, |old: u32| old.max(length)));
    }
    longest
}

pub(super) fn input(path: &Path) -> io::Result<BufReader<Box<dyn Read>>> {
    let file = File::open(path)?;
    let reader: Box<dyn Read> = if path.extension().is_some_and(|ext| ext == "gz") {
        Box::new(MultiGzDecoder::new(file))
    } else {
        Box::new(file)
    };
    Ok(BufReader::with_capacity(128 * 1024, reader))
}

pub(super) fn record(
    reader: &mut dyn BufRead,
    record: &mut Record,
    sample: &str,
    file: &str,
    first: bool,
) -> Result<bool> {
    record.read(reader).map_err(|error| {
        let issue = match error {
            FastqError::Format if first => failure::not_fastq(sample, file),
            FastqError::Read(error) if error.kind() == io::ErrorKind::PermissionDenied => {
                failure::missing_input(sample, Some(file))
            }
            _ => failure::damaged(sample, file),
        };
        failure::Reported(issue).into()
    })
}

fn origin<'a>(sources: &HashMap<&str, &'a str>, file: &'a str) -> &'a str {
    sources.get(file).copied().unwrap_or(file)
}

pub(super) fn prefix(
    project: &Path,
    sample: &Sample,
    sources: &HashMap<&str, &str>,
    first: &Path,
    second: Option<&Path>,
    limit: u64,
    stop: &dyn Fn() -> Result<()>,
) -> Result<u64> {
    let mut out1 = BufWriter::new(File::create(first)?);
    let mut out2 = second.map(File::create).transpose()?.map(BufWriter::new);
    let count = read_pairs(project, sample, sources, limit, stop, |r1, r2| {
        r1.write(&mut out1)?;
        if let (Some(r2), Some(output)) = (r2, &mut out2) {
            r2.write(output)?;
        }
        Ok(())
    })?;
    out1.flush()?;
    if let Some(mut out2) = out2 {
        out2.flush()?;
    }
    Ok(count)
}

pub(super) fn read_pairs(
    project: &Path,
    sample: &Sample,
    sources: &HashMap<&str, &str>,
    limit: u64,
    stop: &dyn Fn() -> Result<()>,
    mut visit: impl FnMut(&Record, Option<&Record>) -> Result<()>,
) -> Result<u64> {
    let mut r1 = Record::default();
    let mut r2 = Record::default();
    let mut count = 0;
    for lane in &sample.lanes {
        let at1 = &lane[0];
        let path1 = origin(sources, at1);
        let mut in1 = input(&project.join(at1))
            .map_err(|_| failure::Reported(failure::missing_input(&sample.name, Some(path1))))?;
        let mut in2 = lane
            .get(1)
            .map(|at2| {
                let path2 = origin(sources, at2);
                let reader = input(&project.join(at2)).map_err(|_| {
                    failure::Reported(failure::missing_input(&sample.name, Some(path2)))
                })?;
                Ok::<_, anyhow::Error>((path2, reader))
            })
            .transpose()?;
        let mut first_in_lane = true;
        loop {
            if count % 1024 == 0 {
                stop()?;
            }
            let has1 = record(&mut in1, &mut r1, &sample.name, path1, first_in_lane)?;
            if let Some((path2, in2)) = &mut in2 {
                let has2 = record(in2, &mut r2, &sample.name, path2, first_in_lane)?;
                if has1 != has2 {
                    return Err(
                        failure::Reported(failure::pair(&sample.name, Some(path2), true)).into(),
                    );
                }
                if has2 && r1.id() != r2.id() {
                    return Err(
                        failure::Reported(failure::pair(&sample.name, Some(path2), false)).into(),
                    );
                }
            }
            if !has1 {
                break;
            }
            visit(&r1, in2.is_some().then_some(&r2))?;
            first_in_lane = false;
            count += 1;
            if count == limit {
                break;
            }
        }
        if count == limit {
            break;
        }
    }
    Ok(count)
}

pub(super) struct Probe<'a> {
    pub project: &'a Path,
    pub salmon: &'a Path,
    pub index: &'a Path,
    pub threads: u32,
    pub sources: HashMap<&'a str, &'a str>,
}

impl Probe<'_> {
    pub(super) fn sample(
        &self,
        sample: &Sample,
        scratch: &Path,
        stop: &dyn Fn() -> Result<()>,
    ) -> Result<ReadsCheckedSample> {
        let first = scratch.join("first.fastq");
        let second = (sample.lanes[0].len() == 2).then(|| scratch.join("second.fastq"));
        let count = prefix(
            self.project,
            sample,
            &self.sources,
            &first,
            second.as_deref(),
            LIMIT,
            stop,
        )?;
        let mut result = ReadsCheckedSample {
            sample: sample.name.clone(),
            examined: count,
            percent_counted: 0.,
            library_type: None,
            kit: None,
        };
        if count == 0 {
            let file = origin(&self.sources, &sample.lanes[0][0]);
            let name = Path::new(file)
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or(file);
            return Err(failure::Reported(failure::issue(
                ReadsFailureKind::DamagedFastq,
                Some(&sample.name),
                Some(file),
                format!("{name} contains no reads."),
                "Check the copy from the sequencer, or leave this sample out.",
                &[
                    ReadsAction::ReplaceFastq,
                    ReadsAction::Continue,
                    ReadsAction::LeaveOut,
                ],
            ))
            .into());
        }
        let out = scratch.join("probe");
        let log = self
            .project
            .join("results/reads/logs")
            .join(format!("{}.check.log", sample.name));
        let redirect = File::create(&log)?;
        let mut command = if cfg!(target_os = "linux") {
            let mut command = Command::new("nice");
            command.args(["-n", "10"]).arg(self.salmon);
            command
        } else {
            Command::new(self.salmon)
        };
        command
            .args(["--no-version-check", "quant", "--index"])
            .arg(self.index)
            .args(["--libType", "A", "--skipQuant", "--threads"])
            .arg(self.threads.to_string())
            .arg("--output")
            .arg(&out)
            .stdout(redirect.try_clone()?)
            .stderr(redirect);
        if let Some(second) = second {
            command
                .arg("--mates1")
                .arg(first)
                .arg("--mates2")
                .arg(second);
        } else {
            command.arg("--unmatedReads").arg(first);
        }
        let status = command.status().map_err(|err| {
            if matches!(
                err.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::PermissionDenied
            ) {
                return anyhow::Error::from(failure::Reported(failure::missing_tool("Salmon")));
            }
            anyhow::Error::from(err)
        })?;
        stop()?;
        let meta = summary::salmon_info(&out);
        // A zero-match probe has useful measurements. Salmon writes them
        // before returning a failure for this outcome.
        if meta.no_fragments_mapped(count) {
            return Ok(result);
        }
        if !status.success() || meta.percent_mapped.is_none() {
            use std::os::unix::process::ExitStatusExt;
            let issue = failure::classify(
                ReadsStage::CountingSamples,
                Some(&sample.name),
                None,
                &failure::log_tail(&log),
                status.signal() == Some(libc::SIGKILL),
            );
            return Err(failure::Reported(issue))
                .context("Salmon could not finish the quick check.");
        }
        result.percent_counted = meta.percent_mapped.unwrap_or_default();
        result.library_type = meta.library_type();
        Ok(result)
    }
}

pub(super) fn warnings(
    probes: &[ReadsCheckedSample],
    library_types: &[String],
    reference: &ReadsReferenceUsed,
) -> Vec<ReadsFailure> {
    let mut types = BTreeMap::<_, usize>::new();
    for library in library_types.iter().map(String::as_str).chain(
        probes
            .iter()
            .filter(|probe| probe.percent_counted >= 30.)
            .filter_map(|probe| probe.library_type.as_deref()),
    ) {
        *types.entry(library).or_default() += 1;
    }
    let maximum = types.values().copied().max().unwrap_or_default();
    let mut most = types.iter().filter(|(_, frequency)| **frequency == maximum);
    let first = most.next().map(|(&library, _)| library);
    let types_are_tied = most.next().is_some();
    let usual = first.filter(|_| !types_are_tied);
    probes
        .iter()
        .filter_map(|probe| {
            if probe.percent_counted < 30. {
                Some(failure::low_mapping(
                    &probe.sample,
                    probe.percent_counted,
                    reference,
                ))
            } else if let (Some(library), Some(usual)) = (probe.library_type.as_deref(), usual) {
                (library != usual).then(|| {
                    failure::library_type(
                        &probe.sample,
                        summary::library_label(library),
                        summary::library_label(usual),
                    )
                })
            } else if types_are_tied {
                probe.library_type.as_deref().map(|library| {
                    failure::mixed_libraries(&probe.sample, summary::library_label(library))
                })
            } else {
                None
            }
        })
        .collect()
}

/// The quick check's warnings when one reads folder holds several
/// experiments (`docs/design/experiment-groups-plan.md`, section 3.2):
/// each sample's library type is compared with its own experiment's usual
/// type, so an experiment made with another kit doesn't stop the run.
/// `completed` holds the samples already counted, with their library type;
/// `experiments` each sample's experiment (`""` for none, and for every
/// sample of a folder of one experiment). The warnings keep the samples'
/// order.
pub(super) fn warnings_within(
    probes: &[ReadsCheckedSample],
    completed: &[(String, String)],
    experiments: &HashMap<String, String>,
    reference: &ReadsReferenceUsed,
) -> Vec<ReadsFailure> {
    let of = |sample: &str| experiments.get(sample).map(String::as_str).unwrap_or("");
    let groups: BTreeSet<&str> = probes.iter().map(|probe| of(&probe.sample)).collect();
    let mut found = Vec::new();
    for group in groups {
        let inside: Vec<ReadsCheckedSample> = probes
            .iter()
            .filter(|probe| of(&probe.sample) == group)
            .cloned()
            .collect();
        let types: Vec<String> = completed
            .iter()
            .filter(|(sample, _)| of(sample) == group)
            .map(|(_, library)| library.clone())
            .collect();
        found.extend(warnings(&inside, &types, reference));
    }
    let place = |issue: &ReadsFailure| {
        probes
            .iter()
            .position(|probe| Some(&probe.sample) == issue.sample.as_ref())
            .unwrap_or(usize::MAX)
    };
    found.sort_by_key(place);
    found
}

/// A checksum list is local to the reads folder (or one of its two
/// ancestor folders, when files were found in sample/lane folders).
pub(super) fn checksum_lists(sources: &HashMap<&str, &str>) -> Vec<ReadsChecksumList> {
    let mut found = BTreeSet::new();
    for source in sources.values() {
        for directory in Path::new(source).ancestors().skip(1).take(3) {
            for name in ["MD5.txt", "md5sum.txt"] {
                let path = directory.join(name);
                if fs::symlink_metadata(&path).is_ok_and(|info| info.is_file()) {
                    found.insert(path);
                }
            }
        }
    }
    found
        .into_iter()
        .map(|file| ReadsChecksumList {
            file: file.to_string_lossy().into_owned(),
            matched_files: 0,
            named_files: None,
            selected_files: 0,
        })
        .collect()
}

pub(super) struct Checksums {
    pub lists: Vec<ReadsChecksumList>,
    expected: HashMap<PathBuf, Vec<(usize, String)>>,
    checked: BTreeSet<(usize, PathBuf)>,
}

fn checksum_line(row: &str) -> Option<(&str, &str)> {
    let row = row.trim_end_matches('\r');
    let (digest, file) = if let Some(bsd) = row.strip_prefix("MD5 (") {
        let (file, digest) = bsd.rsplit_once(") = ")?;
        (digest, file)
    } else {
        let (digest, file) = row.split_once(char::is_whitespace)?;
        (digest, file.trim_start().trim_start_matches('*'))
    };
    (digest.len() == 32 && digest.bytes().all(|b| b.is_ascii_hexdigit()))
        .then_some((digest, file.strip_prefix("./").unwrap_or(file)))
}

impl Checksums {
    pub(super) fn read(mut lists: Vec<ReadsChecksumList>, sources: &HashMap<&str, &str>) -> Self {
        let named: HashMap<_, _> = sources
            .values()
            .map(|source| (Path::new(source), PathBuf::from(source)))
            .collect();
        let mut expected = HashMap::<PathBuf, Vec<(usize, String)>>::new();
        for (index, list) in lists.iter_mut().enumerate() {
            let at = Path::new(&list.file);
            let Some(directory) = at.parent() else {
                continue;
            };
            let Ok(file) = File::open(at) else { continue };
            let mut paths = BTreeSet::new();
            // Only compare against the selected inputs. A list can contain
            // additional samples or name absolute paths to unrelated files.
            for row in BufReader::new(file.take(16 * 1024 * 1024))
                .lines()
                .map_while(Result::ok)
            {
                let Some((digest, file)) = checksum_line(&row) else {
                    continue;
                };
                let path = directory.join(file);
                if let Some(path) = named.get(path.as_path()) {
                    expected
                        .entry(path.to_path_buf())
                        .or_default()
                        .push((index, digest.to_ascii_lowercase()));
                }
                paths.insert(path);
            }
            list.named_files = Some(paths.len());
            list.selected_files = paths
                .iter()
                .filter(|path| named.contains_key(path.as_path()))
                .count();
        }
        Self {
            lists,
            expected,
            checked: BTreeSet::new(),
        }
    }

    pub(super) fn verify(
        &mut self,
        project: &Path,
        sample: &Sample,
        sources: &HashMap<&str, &str>,
        stop: &dyn Fn() -> Result<()>,
    ) -> Result<()> {
        let mut buffer = vec![0; 512 * 1024];
        for relative in sample.lanes.iter().flatten() {
            let path = origin(sources, relative);
            let Some(expected) = self.expected.get(Path::new(path)) else {
                continue;
            };
            let mut file = File::open(project.join(relative))
                .map_err(|_| failure::Reported(failure::missing_input(&sample.name, Some(path))))?;
            let mut digest = Md5::new();
            loop {
                stop()?;
                let n = file.read(&mut buffer)?;
                if n == 0 {
                    break;
                }
                digest.update(&buffer[..n]);
            }
            let found = sandhill_proto::hex(&digest.finalize());
            for (index, digest) in expected {
                if found != *digest {
                    let name = Path::new(path)
                        .file_name()
                        .and_then(|name| name.to_str())
                        .unwrap_or(path);
                    let list = Path::new(&self.lists[*index].file)
                        .file_name()
                        .and_then(|name| name.to_str())
                        .unwrap_or("the checksum list");
                    return Err(failure::Reported(failure::issue(
                        ReadsFailureKind::Checksum, Some(&sample.name), Some(path),
                        format!("{name} doesn't match the facility's checksum in {list}."),
                        "Copy the FASTQ file again and continue counting, or leave this sample out.",
                        &[ReadsAction::ReplaceFastq, ReadsAction::Continue, ReadsAction::LeaveOut],
                    )).into());
                }
                if self.checked.insert((*index, PathBuf::from(path))) {
                    self.lists[*index].matched_files += 1;
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod read_length_tests {
    use super::*;
    use proptest::prelude::*;

    fn fastq(lengths: &[usize]) -> Vec<u8> {
        let mut text = Vec::new();
        for (i, &n) in lengths.iter().enumerate() {
            text.extend(format!("@r{i}\n{}\n+\n{}\n", "A".repeat(n), "I".repeat(n)).bytes());
        }
        text
    }

    #[test]
    fn a_trimmed_first_read_does_not_make_the_library_short() {
        let text = fastq(&[24, 51, 51, 50]);
        assert_eq!(longest_read(&mut &text[..], READ_LENGTH_READS), Some(51));
        assert_eq!(longest_read(&mut &b""[..], READ_LENGTH_READS), None);
    }

    proptest! {
        /// The read length is the longest of the first reads looked at,
        /// wherever in them the long ones are.
        #[test]
        fn the_length_is_the_longest_of_the_first_reads(
            lengths in prop::collection::vec(1usize..160, 1..40),
            reads in 1usize..50,
        ) {
            let text = fastq(&lengths);
            let expected = lengths.iter().take(reads).max().map(|&n| n as u32);
            prop_assert_eq!(longest_read(&mut &text[..], reads), expected);
        }
    }
}
