//! Resolve one filtered 10x matrix per sample and keep the individual GEO files.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

use anyhow::{Result, bail, ensure};
use flate2::{Compression, write::GzEncoder};
use sandhill_proto::{
    DiskStats, GeoAuthorFile, GeoAvailability, GeoKind, GeoSkipped, GeoStage, GeoStudy, GeoTenx,
    GuidedInput, GuidedInputRole, GuidedKind, hex,
};
use sha2::{Digest, Sha256};

use super::{
    BUFFER, DigestWriter, Download, Factors, Geo, Provenance, Selected, Task, finish_inputs,
    guided, listed_study, record, safe_name, validate_factors,
};
use crate::quick::cell_ranger::{FILTERED, FILTERED_H5, check_downloaded_matrix};

const RAW: &str = "Only a raw matrix, with empty droplets.";
const AMBIGUOUS: &str = "Several 10x file sets; Sandhill can't tell which to use.";
const MISSING: &str = "No 10x files.";
const LARGE_TABLE: u64 = 10 * 1024 * 1024;
const MAX_RESERVE_BYTES: u64 = 20 * 1024 * 1024 * 1024;

// Sorted by destination basename, also the byte order for the matrix digest.
const MEX: [&str; 3] = ["barcodes.tsv.gz", "features.tsv.gz", "matrix.mtx.gz"];

pub(super) struct FileKind {
    part: Option<usize>,
    key: String,
    raw: bool,
    filtered: bool,
}

pub(super) fn file(name: &str) -> Option<FileKind> {
    let lower = name.to_ascii_lowercase();
    let (stem, gzip) = lower
        .strip_suffix(".gz")
        .map_or((lower.as_str(), false), |s| (s, true));
    let (stem, suffix) = stem.rsplit_once('.')?;
    let mut words: Vec<_> = stem
        .split(|ch: char| !ch.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    let part = match suffix {
        "h5" if !gzip => None,
        "tsv" | "mtx" => {
            // The role can occur before or after identifying sample words.
            let (index, part) = words.iter().enumerate().rev().find_map(|(index, word)| {
                let part = match (suffix, *word) {
                    ("tsv", "barcodes") => 0,
                    ("tsv", "features" | "genes") => 1,
                    ("mtx", "matrix") => 2,
                    _ => return None,
                };
                Some((index, part))
            })?;
            words.remove(index);
            Some(part)
        }
        _ => return None,
    };
    let raw = words
        .iter()
        .any(|word| matches!(*word, "raw" | "unfiltered"));
    let filtered = words.contains(&"filtered");
    Some(FileKind {
        part,
        key: words.join("_"),
        raw,
        filtered,
    })
}

fn table_suffix(suffix: &str) -> bool {
    matches!(suffix, "csv" | "tsv" | "txt")
}

fn whole_suffix(name: &str) -> Option<String> {
    let lower = name.to_ascii_lowercase();
    let name = lower.strip_suffix(".gz").unwrap_or(&lower);
    let (_, suffix) = name.rsplit_once('.')?;
    Some(suffix.to_owned())
}

pub(super) fn whole_study_name(name: &str) -> bool {
    whole_study_file(name, Some(LARGE_TABLE))
}

pub(super) fn whole_study_file(name: &str, bytes: Option<u64>) -> bool {
    whole_suffix(name).is_some_and(|suffix| {
        matches!(suffix.as_str(), "h5ad" | "rds" | "rda" | "rdata" | "loom")
            || table_suffix(&suffix) && bytes.is_some_and(|size| size >= LARGE_TABLE)
    })
}

#[derive(Default)]
struct Parts {
    files: [Option<GeoAuthorFile>; 3],
    duplicate: bool,
    filtered: bool,
}

fn choose(files: Vec<GeoAuthorFile>) -> std::result::Result<Vec<GeoAuthorFile>, &'static str> {
    let mut mex = BTreeMap::<String, Parts>::new();
    let mut choices = Vec::new();
    let mut raw = false;
    let mut other = false;
    for input in files {
        let Some(kind) = file(&input.name) else {
            continue;
        };
        if kind.raw {
            raw = true;
            continue;
        }
        other = true;
        if let Some(part) = kind.part {
            let entry = mex.entry(kind.key).or_default();
            entry.filtered = kind.filtered;
            entry.duplicate |= entry.files[part].replace(input).is_some();
        } else {
            choices.push((kind.filtered, false, vec![input]));
        }
    }
    choices.extend(mex.into_values().filter_map(|part| {
        let [Some(barcodes), Some(features), Some(matrix)] = part.files else {
            return None;
        };
        Some((
            part.filtered,
            part.duplicate,
            vec![barcodes, features, matrix],
        ))
    }));
    if choices.iter().any(|(filtered, _, _)| *filtered) {
        choices.retain(|(filtered, _, _)| *filtered);
    }
    match choices.len() {
        0 if raw && !other => Err(RAW),
        0 => Err(MISSING),
        1 => {
            let (_, duplicate, files) = choices.pop().expect("one matrix choice");
            if duplicate { Err(AMBIGUOUS) } else { Ok(files) }
        }
        _ => Err(AMBIGUOUS),
    }
}

pub(super) fn describe(study: &mut GeoStudy, files: Vec<GeoAuthorFile>, whole: Vec<GeoAuthorFile>) {
    let mut by_sample = HashMap::<String, Vec<GeoAuthorFile>>::new();
    for input in files {
        if let Some(gsm) = &input.gsm {
            by_sample.entry(gsm.clone()).or_default().push(input);
        }
    }
    let mut seen = HashSet::new();
    for sample in study
        .samples
        .iter()
        .filter(|sample| seen.insert(&sample.gsm))
    {
        match choose(by_sample.remove(&sample.gsm).unwrap_or_default()) {
            Ok(files) => {
                let bytes = files
                    .iter()
                    .try_fold(0_u64, |sum, file| sum.checked_add(file.bytes?));
                study.tenx.push(GeoTenx {
                    gsm: sample.gsm.clone(),
                    files,
                    bytes,
                });
            }
            Err(reason) => study.tenx_skipped.push(GeoSkipped {
                gsm: sample.gsm.clone(),
                reason: reason.to_owned(),
            }),
        }
    }
    // A majority of per-sample 10x matrices outweighs GEO's bulk label and
    // ready counts. Both sources remain available for the user's choice.
    if study.tenx.len() > seen.len() / 2 {
        study.kind = GeoKind::SingleCell;
    }
    if study.tenx.is_empty() {
        study.whole_study_files = whole;
    }
}

struct Space {
    disk: Option<DiskStats>,
    saved: u64,
    pending: u64,
}

impl Space {
    fn new(geo: &Geo, parent: &str, bytes: u64) -> Result<Self> {
        let disk = Self::mock_disk(geo, parent).or_else(|| crate::system::disk(Path::new(parent)));
        let space = Self {
            disk,
            saved: 0,
            pending: bytes,
        };
        space.limit(0)?;
        Ok(space)
    }

    fn mock_disk(geo: &Geo, parent: &str) -> Option<DiskStats> {
        // Only the local HTTP fixtures can replace the disk measurements.
        geo.ftp
            .strip_prefix("http://127.0.0.1:")?
            .parse::<u16>()
            .ok()?;
        let value = std::env::var("SANDHILL_TEST_GEO_DISK_BYTES").ok()?;
        let (total, available) = value.split_once(',')?;
        let total: u64 = total.parse().ok()?;
        let available: u64 = available.parse().ok()?;
        Some(DiskStats {
            path: parent.into(),
            total,
            used: total.checked_sub(available)?,
            available,
        })
    }

    fn limit(&self, bytes: u64) -> Result<u64> {
        let Some(disk) = &self.disk else {
            return Ok(u64::MAX);
        };
        let reserve = disk.total.div_ceil(10).min(MAX_RESERVE_BYTES);
        let needed = self
            .saved
            .saturating_add(self.pending)
            .saturating_add(bytes);
        ensure!(
            disk.available
                .checked_sub(needed)
                .is_some_and(|left| left >= reserve),
            "The GEO download needs {}. Available space: {}. The download would leave less than {} free. Free up space or keep fewer samples.",
            size(needed),
            size(disk.available),
            if reserve == MAX_RESERVE_BYTES {
                "20 GB"
            } else {
                "10% of the disk"
            }
        );
        Ok(disk.available - reserve - self.saved - self.pending)
    }
}

fn size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 * 1024 {
        format!("{:.2} GB", bytes as f64 / (1024. * 1024. * 1024.))
    } else if bytes >= 1024 * 1024 {
        format!("{:.2} MB", bytes as f64 / (1024. * 1024.))
    } else if bytes >= 1024 {
        format!("{:.2} KB", bytes as f64 / 1024.)
    } else {
        format!("{bytes} bytes")
    }
}

pub(super) fn create(
    language: sandhill_proto::GuidedLanguage,
    id: &str,
    parent: &str,
    name: &str,
    keep: &HashSet<String>,
    factors: Factors<'_>,
    task: &Task,
) -> Result<PathBuf> {
    let geo = Geo::new();
    let (study, _, _) = listed_study(&geo, id, Some(task))?;
    task.check()?;
    if let GeoAvailability::SuperSeries { parts } = &study.availability {
        bail!(
            "This is a group of studies (a SuperSeries). Choose one: {}.",
            parts.join(", ")
        );
    }
    for skipped in &study.tenx_skipped {
        ensure!(
            !keep.contains(&skipped.gsm),
            "{}: {}",
            skipped.gsm,
            skipped.reason
        );
    }
    let tenx: HashMap<_, _> = study
        .tenx
        .iter()
        .filter(|sample| keep.contains(&sample.gsm))
        .map(|sample| (sample.gsm.as_str(), &sample.files))
        .collect();
    ensure!(
        tenx.len() == keep.len(),
        "Some chosen samples no longer have 10x files. Look up the study again."
    );
    let mut names = HashSet::new();
    names.insert(format!("{id}_samples.tsv").to_ascii_lowercase());
    let mut seen = HashSet::new();
    let mut chosen = Vec::with_capacity(keep.len());
    for sample in study
        .samples
        .iter()
        .filter(|sample| keep.contains(&sample.gsm) && seen.insert(&sample.gsm))
    {
        let mut base = safe_name(&sample.title);
        base.truncate(240);
        let mut name = base.clone();
        for suffix in 2.. {
            if names.insert(name.to_ascii_lowercase()) {
                break;
            }
            name = format!("{base}.{suffix}");
        }
        chosen.push(Selected {
            sample,
            name,
            col: 0,
        });
    }
    validate_factors(&factors, &chosen)?;
    let files = tenx.values().flat_map(|files| files.iter());
    let count = u32::try_from(files.clone().count())?;
    let known = files
        .filter_map(|file| file.bytes)
        .fold(0_u64, u64::saturating_add);
    let mut space = Space::new(&geo, parent, known)?;
    // The preflight checks the known bytes before any sample transfer. The
    // exact HTTP lengths and downloaded bytes are checked as files arrive.
    let provenance = Provenance {
        accession: id,
        genome: "",
        date: record::today(),
    };
    guided::create_with_inputs(GuidedKind::SingleCell, language, parent, name, |data| {
        let mut inputs = Vec::new();
        let mut index = 0;
        for selected in &chosen {
            let files = tenx[selected.sample.gsm.as_str()];
            let h5 = files.len() == 1;
            let basename = if h5 { FILTERED_H5 } else { FILTERED };
            let matrix = format!("{}/{basename}", selected.name);
            let path = data.join(&matrix);
            if h5 {
                fs::create_dir(data.join(&selected.name))?;
            } else {
                fs::create_dir_all(&path)?;
            }
            let mut digest = Sha256::new();
            for (i, file) in files.iter().enumerate() {
                index += 1;
                let filename = if h5 {
                    matrix.clone()
                } else {
                    format!("{matrix}/{}", MEX[i])
                };
                if !h5 {
                    digest.update(MEX[i].as_bytes());
                }
                space.pending = space.pending.saturating_sub(file.bytes.unwrap_or_default());
                let (source, local, saved, hash) = keep_file(
                    &geo,
                    file,
                    &data.join(&filename),
                    [index, count],
                    &digest,
                    &space,
                    task,
                )?;
                digest = hash;
                space.saved = space.saved.saturating_add(saved);
                let mut input = provenance.downloaded(
                    GuidedInputRole::CellRanger,
                    &filename,
                    &file.url,
                    source,
                    local,
                );
                if h5 {
                    input.sample = Some(selected.name.clone());
                }
                inputs.push(input);
            }
            check_downloaded_matrix(&path)
                .map_err(|err| anyhow::anyhow!("Sample '{}': {err}", selected.sample.title))?;
            if !h5 {
                // The Guide opens one matrix directory per sample. The three
                // records above track where each file in that directory came from.
                inputs.push(GuidedInput {
                    bytes: None,
                    role: GuidedInputRole::CellRanger,
                    file: format!("data/{matrix}"),
                    sha256: hex(&digest.finalize()),
                    source: format!(
                        "{}/geo/query/acc.cgi?acc={}",
                        super::WEB,
                        selected.sample.gsm
                    ),
                    sample: Some(selected.name.clone()),
                    downloaded: None,
                });
            }
        }
        finish_inputs(data, &study, &chosen, None, factors, inputs, task)
    })
}

fn keep_file(
    geo: &Geo,
    file: &GeoAuthorFile,
    path: &Path,
    index: [u32; 2],
    matrix: &Sha256,
    space: &Space,
    task: &Task,
) -> Result<(String, String, u64, Sha256)> {
    let gzip = file.name.to_ascii_lowercase().ends_with(".gz");
    let compress = !gzip && path.extension().is_some_and(|ext| ext == "gz");
    Download::retry(
        geo,
        &file.url,
        &file.name,
        GeoStage::Files,
        Some(index),
        task,
        |mut download| {
            let limit = space.limit(download.body.total.unwrap_or_default())?;
            // The project is discarded on failure; a retry truncates this file
            // and starts both checksums again from before the failed transfer.
            let mut output = BufWriter::with_capacity(BUFFER, File::create(path)?);
            let mut hash = matrix.clone();
            let mut magic = [0; 2];
            if gzip {
                download.read_exact(&mut magic)?;
                ensure!(
                    magic == [0x1f, 0x8b],
                    "GEO didn't return a gzip file for {}.",
                    file.name
                );
            }
            let copy_limit = limit.saturating_add(1).saturating_sub(download.body.bytes);
            let mut reader = download.by_ref().take(copy_limit);
            let local = if gzip || compress {
                let mut hashed = DigestWriter {
                    writer: &mut output,
                    hash,
                };
                let local = if compress {
                    let mut writer =
                        GzEncoder::new(DigestWriter::new(&mut hashed), Compression::fast());
                    io::copy(&mut reader, &mut writer)?;
                    Some(writer.finish()?.finish()?)
                } else {
                    hashed.write_all(&magic)?;
                    io::copy(&mut reader, &mut hashed)?;
                    None
                };
                hash = hashed.hash;
                local
            } else {
                io::copy(&mut reader, &mut output)?;
                None
            };
            output.flush()?;
            let saved = output.get_ref().metadata()?.len();
            space.limit(download.body.bytes.max(saved))?;
            let source = download.finish()?;
            let local = local.unwrap_or_else(|| source.clone());
            Ok((source, local, saved, hash))
        },
    )
}
