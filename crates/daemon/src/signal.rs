//! The Signal tab's reading of bigWig tracks, beside the files: one call
//! answers every track's columns for a window, so a view costs one trip
//! to the server (`docs/design/done/genome-browser-plan.md`, section 3).
//!
//! bigtools (MIT) reads the files. Open files are kept in a small pool,
//! so a later view of the same tracks skips reading their headers; what
//! was read from disk is left to the system's own cache, nothing is kept
//! on disk, and a file that changed (a run done again) is opened afresh.

pub mod changed;
pub mod copy;
pub mod genes;
pub mod kept;
pub mod regions;
pub mod summary;

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::UNIX_EPOCH;

use anyhow::{Context, Result, bail, ensure};
use bigtools::BigWigRead;
use bigtools::utils::reopen::ReopenableFile;
use sandhill_proto::{
    ATAC_REGIONS, SIGNAL_MAX_COLUMNS, SIGNAL_MAX_TRACKS, SignalChromosome, SignalColumns,
    SignalDescription, SignalTrack, SignalTrackInfo, encode_signal,
};

/// Answers [`sandhill_proto::Call::SignalDescribe`] for the ATAC-seq
/// analysis in `project`: its tracks from the run's record, their
/// chromosomes from the first track whose header reads, the open
/// regions' file and the gene file's state.
pub fn describe(project: &Path) -> Result<SignalDescription> {
    let analysis = crate::quick::guided::read(project)?;
    ensure!(
        analysis.kind.peaks(),
        "The Signal belongs to a Bulk ATAC-seq or ChIP-seq analysis."
    );
    let reads = analysis.reads.as_ref().context("Find the peaks first.")?;
    let pipeline = reads.pipeline.as_deref().context("Find the peaks first.")?;
    let atac = pipeline
        .atac
        .as_ref()
        .context("This analysis has no ATAC-seq run on record. Find the peaks first.")?;
    let tracks: Vec<SignalTrackInfo> = atac
        .outputs
        .tracks
        .iter()
        .filter_map(|track| {
            Some(SignalTrackInfo {
                path: project.join(&track.path).to_string_lossy().into_owned(),
                group: track.group.clone()?,
                sample: track.sample.clone(),
                bytes: track.bytes,
                control: track.control,
                scale: track.scale,
            })
        })
        .collect();
    let chromosomes = tracks
        .iter()
        .find_map(|track| chromosomes_of(Path::new(&track.path)))
        .unwrap_or_default();
    let regions = atac.outputs.regions.as_deref().unwrap_or(ATAC_REGIONS);
    let regions = project.join(regions);
    let genome = pipeline.reference.genome.clone();
    Ok(SignalDescription {
        tracks,
        chromosomes,
        regions: regions
            .is_file()
            .then(|| regions.to_string_lossy().into_owned()),
        genes: kept::state(project),
        // "GRCh38.p14" is said "GRCh38".
        genome: genome
            .split_once(".p")
            .filter(|(_, patch)| patch.chars().all(|c| c.is_ascii_digit()))
            .map_or(genome.clone(), |(name, _)| name.to_owned()),
        // Left out in Read quality: recorded on Find the peaks.
        left_out: analysis
            .steps
            .iter()
            .filter(|step| step.id == sandhill_proto::GuidedStepId::FindPeaks)
            .flat_map(|step| &step.left_out)
            .map(|left| left.sample.clone())
            .collect(),
        groups_skipped: atac.group_tracks_skipped,
    })
}

/// The chromosomes in a track's header, or none when it can't be read.
fn chromosomes_of(path: &Path) -> Option<Vec<SignalChromosome>> {
    let meta = std::fs::metadata(path).ok()?;
    let mtime_ms = meta
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |since| since.as_millis() as i64);
    let open = take(path, meta.len(), mtime_ms).ok()?;
    let chromosomes = open
        .reader
        .chroms()
        .iter()
        .map(|chrom| SignalChromosome {
            name: chrom.name.clone(),
            length: chrom.length,
        })
        .collect();
    give_back(open);
    Some(chromosomes)
}

use summary::{Columns, Record};

/// How many open files the pool keeps: two analyses' tracks.
const KEPT_OPEN: usize = 32;

struct Open {
    path: PathBuf,
    size: u64,
    mtime_ms: i64,
    reader: BigWigRead<ReopenableFile>,
}

static POOL: Mutex<Vec<Open>> = Mutex::new(Vec::new());

/// Answers [`sandhill_proto::Call::SignalRead`]: each track read on its
/// own thread, a track that can't be read answered with its reason.
pub fn read(
    tracks: &[String],
    chromosome: &str,
    start: u32,
    end: u32,
    columns: u32,
) -> Result<SignalColumns> {
    if tracks.len() > SIGNAL_MAX_TRACKS {
        bail!("At most {SIGNAL_MAX_TRACKS} tracks are read at once.");
    }
    if columns > SIGNAL_MAX_COLUMNS {
        bail!("At most {SIGNAL_MAX_COLUMNS} columns are read at once.");
    }
    let Some(window) = Columns::new(start, end, columns) else {
        bail!("The window {chromosome}:{start}-{end} in {columns} columns is empty.");
    };
    let answered = std::thread::scope(|scope| {
        let threads: Vec<_> = tracks
            .iter()
            .map(|path| scope.spawn(|| read_track(path, chromosome, &window)))
            .collect();
        threads
            .into_iter()
            .zip(tracks)
            .map(|(thread, path)| {
                thread.join().unwrap_or_else(|_| SignalTrack {
                    error: Some("Sandhill couldn't read this track.".into()),
                    ..empty(path)
                })
            })
            .collect()
    });
    Ok(SignalColumns {
        chromosome: chromosome.to_owned(),
        start,
        end,
        columns: window.count,
        tracks: answered,
    })
}

fn empty(path: &str) -> SignalTrack {
    SignalTrack {
        path: path.to_owned(),
        size: 0,
        mtime_ms: 0,
        level: 0,
        mean: String::new(),
        max: String::new(),
        error: None,
    }
}

fn read_track(path: &str, chromosome: &str, window: &Columns) -> SignalTrack {
    let mut track = empty(path);
    let Ok(meta) = std::fs::metadata(path) else {
        track.error = Some("This track's file isn't there any more.".into());
        return track;
    };
    track.size = meta.len();
    track.mtime_ms = meta
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |since| since.as_millis() as i64);
    let mut open = match take(Path::new(path), track.size, track.mtime_ms) {
        Ok(open) => open,
        Err(error) => {
            track.error = Some(error);
            return track;
        }
    };
    match summarise(&mut open.reader, chromosome, window) {
        Ok((level, means, maxes)) => {
            track.level = level;
            track.mean = encode_signal(&means);
            track.max = encode_signal(&maxes);
            give_back(open);
        }
        // The reader is dropped: after a failed read its place in the
        // file is unknown.
        Err(error) => track.error = Some(format!("Sandhill couldn't read this track: {error}")),
    }
    track
}

/// The level read (0 for base by base) and each column's mean and
/// highest value.
fn summarise(
    reader: &mut BigWigRead<ReopenableFile>,
    chromosome: &str,
    window: &Columns,
) -> Result<(u32, Vec<f32>, Vec<f32>)> {
    // A chromosome a track has no data on is all empty, not a fault.
    if !reader.chroms().iter().any(|chrom| chrom.name == chromosome) {
        let none = vec![f32::NAN; window.count as usize];
        return Ok((0, none.clone(), none));
    }
    let levels: Vec<u32> = reader
        .info()
        .zoom_headers
        .iter()
        .map(|zoom| zoom.reduction_level)
        .collect();
    let mut records = Vec::new();
    let level = match summary::level(levels, window) {
        Some(level) => {
            let found = reader
                .get_zoom_interval(chromosome, window.start, window.end, level)
                .map_err(|error| anyhow::anyhow!("{error}"))?;
            for zoom in found {
                let zoom = zoom?;
                records.push(Record {
                    start: zoom.start,
                    end: zoom.end,
                    covered: zoom.summary.bases_covered as f64,
                    sum: zoom.summary.sum,
                    max: zoom.summary.max_val,
                });
            }
            level
        }
        None => {
            for value in reader.get_interval(chromosome, window.start, window.end)? {
                let value = value?;
                records.push(Record::value(value.start, value.end, value.value));
            }
            0
        }
    };
    let (means, maxes) = summary::summarise(window, records);
    Ok((level, means, maxes))
}

/// An open reader of the file as it is now, from the pool or opened.
fn take(path: &Path, size: u64, mtime_ms: i64) -> Result<Open, String> {
    {
        let mut pool = POOL.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        // A file that changed since it was opened is opened afresh.
        pool.retain(|open| open.path != path || (open.size == size && open.mtime_ms == mtime_ms));
        if let Some(at) = pool.iter().position(|open| open.path == path) {
            return Ok(pool.remove(at));
        }
    }
    match BigWigRead::open_file(path) {
        Ok(reader) => Ok(Open {
            path: path.to_owned(),
            size,
            mtime_ms,
            reader,
        }),
        Err(bigtools::BigWigReadOpenError::IoError(error))
            if error.kind() != std::io::ErrorKind::UnexpectedEof =>
        {
            Err(format!("Sandhill couldn't open this track: {error}"))
        }
        // Another kind of file, or one too short to hold a bigWig's header.
        Err(_) => Err("This file isn't a bigWig track.".into()),
    }
}

fn give_back(open: Open) {
    let mut pool = POOL.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    pool.push(open);
    if pool.len() > KEPT_OPEN {
        pool.remove(0);
    }
}
