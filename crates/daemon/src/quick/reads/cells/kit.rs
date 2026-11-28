//! Identify the barcode layout before counting a library.

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use sandhill_proto::{
    ReadsAction, ReadsCheckedSample, ReadsFailure, ReadsFailureKind, ReadsKit, ReadsKitEvidence,
    ReadsStage,
};

use super::super::{Sample, check, failure};
use super::{command, matrix, wait};

pub(in crate::quick::reads) const PROBE_PAIRS: u64 = 100_000;

pub(in crate::quick::reads) struct List {
    pub kit: ReadsKit,
    pub path: PathBuf,
    barcodes: Vec<u32>,
}

fn base(letter: u8) -> Option<u32> {
    Some(match letter {
        b'A' => 0,
        b'C' => 1,
        b'G' => 2,
        b'T' => 3,
        _ => return None,
    })
}

impl List {
    pub fn load(kit: ReadsKit, path: PathBuf, stop: &dyn Fn() -> Result<()>) -> Result<Self> {
        let mut barcodes = Vec::new();
        for (i, line) in BufReader::new(File::open(&path)?).lines().enumerate() {
            if i % 8192 == 0 {
                stop()?;
            }
            let line = line?;
            ensure!(
                line.len() == 16,
                "Invalid barcode length in the {} list.",
                kit.label()
            );
            let code = line
                .bytes()
                .try_fold(0, |code, letter| Some(code << 2 | base(letter)?))
                .context("A barcode list contains a letter outside A, C, G and T.")?;
            barcodes.push(code);
        }
        ensure!(
            !barcodes.is_empty(),
            "The {} barcode list is empty.",
            kit.label()
        );
        barcodes.sort_unstable();
        barcodes.dedup();
        Ok(Self {
            kit,
            path,
            barcodes,
        })
    }

    fn contains(&self, code: u32) -> bool {
        self.barcodes.binary_search(&code).is_ok()
    }

    pub fn matches(&self, read: &[u8]) -> bool {
        let Some(prefix) = read.get(..16) else {
            return false;
        };
        let mut unknown = None;
        let mut code = 0;
        for (i, &letter) in prefix.iter().enumerate() {
            code <<= 2;
            if let Some(letter) = base(letter.to_ascii_uppercase()) {
                code |= letter;
            } else if unknown.replace(2 * (15 - i)).is_some() {
                return false;
            }
        }
        if let Some(unknown) = unknown {
            return (0..4)
                .filter(|replacement| self.contains(code | (replacement << unknown)))
                .take(2)
                .count()
                == 1;
        }
        self.contains(code)
            || (0..16)
                .flat_map(|i| (1..4).map(move |flip| code ^ (flip << (2 * i))))
                .filter(|&candidate| self.contains(candidate))
                .take(2)
                .count()
                == 1
    }
}

pub(in crate::quick::reads) fn check_library(
    project: &Path,
    sample: &Sample,
    list: &List,
    sources: &HashMap<&str, &str>,
    stop: &dyn Fn() -> Result<()>,
) -> Result<(u64, f64)> {
    let mut cache = HashMap::new();
    let mut valid = 0_u64;
    let total = check::read_pairs(project, sample, sources, u64::MAX, stop, |read1, read2| {
        let read = read1.bases();
        let min = list.kit.read1_letters();
        if read.len() < min || read2.is_none_or(|r| r.bases().len() < 25) {
            return Err(failure::Reported(failure::issue(
                ReadsFailureKind::ShortRead,
                Some(&sample.name),
                None,
                format!(
                    "{} contains a read shorter than its kit needs.",
                    sample.name
                ),
                "Ask the sequencing facility for the full reads.",
                &[ReadsAction::ReplaceFastq, ReadsAction::LeaveOut],
            ))
            .into());
        }
        let key: [u8; 16] = read[..16].try_into().expect("barcode length");
        let matches = match cache.get(&key) {
            Some(&matches) => matches,
            None => {
                let matches = list.matches(&key);
                // Bound memory even for a library with millions of
                // distinct erroneous barcodes.
                if cache.len() < 1_000_000 {
                    cache.insert(key, matches);
                }
                matches
            }
        };
        valid += u64::from(matches);
        Ok(())
    })?;
    Ok((total, 100.0 * valid as f64 / total.max(1) as f64))
}

struct Scores {
    shortest: usize,
    valid: Vec<f64>,
}

fn score(
    path: &Path,
    sample: &str,
    lists: &[List],
    total: u64,
    stop: &dyn Fn() -> Result<()>,
) -> Result<Scores> {
    let mut barcodes = HashMap::<[u8; 16], u64>::new();
    let mut shortest = usize::MAX;
    let mut input = check::input(path)?;
    let mut record = check::Record::default();
    let file = path.to_str().context("A read path must be text.")?;
    while check::record(&mut input, &mut record, sample, file, false)? {
        let bases = record.bases();
        shortest = shortest.min(bases.len());
        if let Some(prefix) = bases.get(..16) {
            let barcode: [u8; 16] = prefix.try_into().expect("barcode length");
            *barcodes.entry(barcode).or_default() += 1;
        }
        if barcodes.len().is_multiple_of(2048) {
            stop()?;
        }
    }
    let mut valid = vec![0.0; lists.len()];
    for (i, (barcode, count)) in barcodes.into_iter().enumerate() {
        if i.is_multiple_of(1024) {
            stop()?;
        }
        for (list, matched) in lists.iter().zip(&mut valid) {
            if list.matches(&barcode) {
                *matched += count as f64 * 100.0 / total.max(1) as f64;
            }
        }
    }
    Ok(Scores { shortest, valid })
}

fn best(scores: &Scores, lists: &[List]) -> Option<(usize, f64)> {
    scores
        .valid
        .iter()
        .copied()
        .enumerate()
        .filter(|&(i, _)| scores.shortest >= lists[i].kit.read1_letters())
        .max_by(|a, b| a.1.total_cmp(&b.1))
}

pub(in crate::quick::reads) struct Probe<'a> {
    pub project: &'a Path,
    pub simpleaf: &'a Path,
    pub index: &'a Path,
    pub home: &'a Path,
    pub lists: &'a [List],
    pub threads: u32,
}

fn feature_library(name: &str) -> bool {
    name.split(|c: char| !c.is_ascii_alphanumeric())
        .any(|word| {
            matches!(
                word.to_ascii_lowercase().as_str(),
                "adt" | "antibody" | "antibodycapture" | "hto" | "hashtag" | "crispr" | "vdj"
            )
        })
}

impl Probe<'_> {
    pub fn sample(
        &self,
        sample: &Sample,
        scratch: &Path,
        sources: &HashMap<&str, &str>,
        stop: &dyn Fn() -> Result<()>,
    ) -> Result<(ReadsCheckedSample, Option<ReadsFailure>)> {
        let first = scratch.join("R1.fastq");
        let second = scratch.join("R2.fastq");
        let n = check::prefix(
            self.project,
            sample,
            sources,
            &first,
            Some(&second),
            PROBE_PAIRS,
            stop,
        )?;
        if n == 0 {
            return Err(
                failure::Reported(failure::damaged(&sample.name, &sample.lanes[0][0])).into(),
            );
        }
        let r1 = score(&first, &sample.name, self.lists, n, stop)?;
        let top = best(&r1, self.lists);
        let mut evidence = ReadsKitEvidence {
            kit: sample.kit,
            read1_letters: r1.shortest,
            percent_valid_barcodes: r1.valid.iter().copied().fold(0.0, f64::max),
        };
        let mut checked = ReadsCheckedSample {
            sample: sample.name.clone(),
            examined: n,
            percent_counted: 0.0,
            library_type: None,
            kit: Some(evidence.clone()),
        };
        let problem = |kind, message, advice, actions: &[ReadsAction]| {
            failure::issue(kind, Some(&sample.name), None, message, advice, actions)
        };
        let r2 = score(&second, &sample.name, self.lists, n, stop)?;
        if let Some((_, reverse)) = best(&r2, self.lists)
            && reverse >= 10.0
            && reverse >= evidence.percent_valid_barcodes * 1.5
        {
            let issue = problem(
                ReadsFailureKind::SwappedReads,
                format!("{}’s barcodes are in the file named R2.", sample.name),
                "Swap read 1 and read 2 for this library.",
                &[ReadsAction::SwapReads, ReadsAction::LeaveOut],
            );
            return Ok((checked, Some(issue)));
        }
        let picked = match sample.kit {
            Some(kit) => Some(
                self.lists
                    .iter()
                    .position(|list| list.kit == kit.barcode_kit())
                    .context("Review the barcode list for the chosen kit.")?,
            ),
            None => top.and_then(|(best, share)| {
                let candidates = self
                    .lists
                    .iter()
                    .enumerate()
                    .filter(|&(i, list)| {
                        r1.shortest >= list.kit.read1_letters()
                            && r1.valid[i] >= 10.0
                            && r1.valid[i] >= share * 0.75
                    })
                    .take(2)
                    .count();
                (candidates == 1).then_some(best)
            }),
        };
        let minimum = sample.kit.map_or(26, ReadsKit::read1_letters);
        if r1.shortest < minimum || r2.shortest < 25 {
            let (mate, letters, need) = if r1.shortest < minimum {
                (1, r1.shortest, minimum)
            } else {
                (2, r2.shortest, 25)
            };
            let issue = problem(
                ReadsFailureKind::ShortRead,
                format!(
                    "{}’s read {mate} has {letters} letters. Counting needs at least {need}.",
                    sample.name
                ),
                "Ask the sequencing facility for the full reads.",
                &[ReadsAction::ReplaceFastq, ReadsAction::LeaveOut],
            );
            return Ok((checked, Some(issue)));
        }
        let Some(picked) = picked else {
            let detail = if evidence.percent_valid_barcodes < 10.0 {
                format!(
                    "Only {:.0}% of {}’s barcodes are on a 10x list. Is this a 10x Chromium library?",
                    evidence.percent_valid_barcodes, sample.name
                )
            } else {
                format!("More than one 10x kit fits {}’s reads.", sample.name)
            };
            let issue = problem(
                ReadsFailureKind::Kit,
                detail,
                "Choose the kit from the sequencing facility’s sample sheet.",
                &[ReadsAction::ChooseKit, ReadsAction::LeaveOut],
            );
            return Ok((checked, Some(issue)));
        };
        let list = &self.lists[picked];
        let mut kit = sample.kit.unwrap_or(list.kit);
        let log = self
            .project
            .join("results/reads/logs")
            .join(format!("{}.check.log", sample.name));
        let measure = |kit: ReadsKit| -> Result<f64> {
            let output = scratch.join(kit.chemistry());
            let status = self.quant(kit, list, &output, &log, [&first, &second], stop)?;
            if status.success() {
                return Ok(100.0 * matrix::placed_reads(&output)? as f64 / n as f64);
            }
            let issue = failure::classify(
                ReadsStage::CountingSamples,
                Some(&sample.name),
                None,
                &failure::log_tail(&log),
                status.code().is_none(),
            );
            if issue.kind == ReadsFailureKind::Other
                && matrix::read_pairs(&output).is_ok_and(|pairs| pairs > 0)
            {
                // A mapper can finish but leave no reads in the orientation
                // or barcode list used by the quantifier.
                return Ok(0.0);
            }
            Err(failure::Reported(issue).into())
        };
        checked.percent_counted = measure(kit)?;
        evidence.percent_valid_barcodes = r1.valid[picked];
        if sample.kit.is_none() && kit == ReadsKit::TenxV2 {
            // These kits share the 737K list. Piscem treats 5′ as a
            // potential read pair and normalizes its direction for simpleaf.
            let three_prime = checked.percent_counted;
            let five_prime = measure(ReadsKit::TenxV25Prime)?;
            if five_prime.max(three_prime) >= 30.0
                && five_prime.max(three_prime) < 1.5 * five_prime.min(three_prime)
            {
                checked.kit = Some(evidence);
                return Ok((
                    checked,
                    Some(problem(
                        ReadsFailureKind::Kit,
                        format!("More than one 10x kit fits {}’s reads.", sample.name),
                        "Choose the kit from the sequencing facility’s sample sheet.",
                        &[ReadsAction::ChooseKit, ReadsAction::LeaveOut],
                    )),
                ));
            }
            if five_prime > three_prime {
                kit = ReadsKit::TenxV25Prime;
                checked.percent_counted = five_prime;
            }
        }
        evidence.kit = Some(kit);
        checked.kit = Some(evidence);
        let issue = if checked.percent_counted < 5.0 && feature_library(&sample.name) {
            Some(problem(
                ReadsFailureKind::GeneExpression,
                format!(
                    "{} carries cell barcodes, but almost none of its reads match genes. It looks like an antibody, hashtag, or other feature library.",
                    sample.name
                ),
                "Check the organism and whether this is a gene expression library.",
                &[ReadsAction::LeaveOut],
            ))
        } else {
            None
        };
        Ok((checked, issue))
    }

    fn quant(
        &self,
        kit: ReadsKit,
        list: &List,
        output: &Path,
        log: &Path,
        [first, second]: [&Path; 2],
        stop: &dyn Fn() -> Result<()>,
    ) -> Result<std::process::ExitStatus> {
        let mut start = command(self.simpleaf, self.home);
        let redirect = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log)?;
        start
            .args(["quant", "--index"])
            .arg(self.index)
            .arg("--reads1")
            .arg(first)
            .arg("--reads2")
            .arg(second)
            .arg("--unfiltered-pl")
            .arg(&list.path)
            .args([
                "--chemistry",
                kit.chemistry(),
                "--min-reads",
                "1",
                "--resolution",
                "cr-like",
                "--expected-ori",
                "fw",
                "--threads",
            ])
            .arg(self.threads.to_string())
            .arg("--output")
            .arg(output)
            .stdout(redirect.try_clone()?)
            .stderr(redirect);
        wait(&mut start, stop)
    }
}

pub(in crate::quick::reads) fn mixed(rows: &[ReadsCheckedSample]) -> Vec<ReadsFailure> {
    let kits: Vec<_> = ReadsKit::ALL
        .into_iter()
        .filter(|&kit| {
            rows.iter()
                .any(|row| row.kit.as_ref().is_some_and(|e| e.kit == Some(kit)))
        })
        .collect();
    if kits.len() < 2 {
        return Vec::new();
    }
    rows.iter()
        .filter_map(|row| {
            let kit = row.kit.as_ref()?.kit?;
            Some(failure::issue(
                ReadsFailureKind::LibraryType,
                Some(&row.sample),
                None,
                format!(
                    "{} uses {}. This analysis has libraries from more than one kit.",
                    row.sample,
                    kit.label()
                ),
                "Continue to count each library with its own kit.",
                &[ReadsAction::GoOn, ReadsAction::LeaveOut],
            ))
        })
        .collect()
}
