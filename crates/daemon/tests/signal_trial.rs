//! Phase 0's measured trial of the Signal tab's reader
//! (`docs/design/done/genome-browser-plan.md`, section 10), on real tracks;
//! not run by default:
//!
//! ```text
//! cargo test -p sandhill-daemon --release --test all signal_trial:: -- --ignored --nocapture
//! ```
//!
//! - `SANDHILL_SIGNAL_TRIAL`: an empty folder for what it writes.
//! - `SANDHILL_SIGNAL_TRIAL_TRACKS`: a file naming the bigWig tracks, a
//!   path a line (the plan's view has eight).
//! - `SANDHILL_SIGNAL_TRIAL_RSCRIPT` (optional): `Rscript` of an R with
//!   rtracklayer; every column is then compared with its `summary()`.
//! - `SANDHILL_SIGNAL_TRIAL_GTF` (optional): the run's annotation; the
//!   gene file is then made from it, into the folder.
//! - `SANDHILL_SIGNAL_TRIAL_FIRST` (optional): the first view,
//!   `chr19:50840000-50884000` unless given.
//!
//! It times the daemon's own answer (`signal::read` and the response line
//! it sends): the first view before anything else has read the tracks,
//! the same view again, then 1,000 windows from 2,000 bases to a whole
//! chromosome, picked the same way every time, read twice. It prints the
//! plan's lines with each measured number, and writes `report.json`.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Instant;

use sandhill_daemon::signal;
use sandhill_proto::{Outcome, ServerMessage, SignalColumns, decode_signal, skips};

const COLUMNS: u32 = 1_360;
const WINDOWS: usize = 1_000;
const SEED: u64 = 0x5349_474e_414c_3030;

/// SplitMix64: the same windows on every machine.
struct Picker(u64);

impl Picker {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// Chromosomes 1 to 22, X and Y as the tracks name them.
fn primary(name: &str) -> bool {
    let rest = name.strip_prefix("chr").unwrap_or(name);
    rest == "X" || rest == "Y" || rest.parse::<u32>().is_ok_and(|n| (1..=22).contains(&n))
}

/// 1,000 windows: a chromosome picked by its length, then a width
/// spread evenly on a log scale from 2,000 bases to the whole
/// chromosome; every 25th window a whole chromosome.
fn windows(chromosomes: &[(String, u32)]) -> Vec<(String, u32, u32)> {
    let total: f64 = chromosomes.iter().map(|(_, l)| f64::from(*l)).sum();
    let mut picker = Picker(SEED);
    (0..WINDOWS)
        .map(|i| {
            let mut at = picker.unit() * total;
            let (name, length) = chromosomes
                .iter()
                .find(|(_, l)| {
                    at -= f64::from(*l);
                    at < 0.0
                })
                .unwrap_or(&chromosomes[chromosomes.len() - 1]);
            let length = *length;
            let span = picker.unit();
            let place = picker.unit();
            if i % 25 == 0 {
                return (name.clone(), 0, length);
            }
            let low = 2_000f64.ln();
            let width = (low + span * (f64::from(length).ln() - low)).exp();
            let width = (width as u32).clamp(2_000, length);
            let start = (place * f64::from(length - width + 1)) as u32;
            (
                name.clone(),
                start.min(length - width),
                start.min(length - width) + width,
            )
        })
        .collect()
}

/// The daemon's whole answer for a view: its reading and the response
/// line it sends.
fn view(tracks: &[String], chromosome: &str, start: u32, end: u32) -> (SignalColumns, usize) {
    let answer = signal::read(tracks, chromosome, start, end, COLUMNS).unwrap();
    let mut line = serde_json::to_vec(&ServerMessage::Response {
        id: 1,
        outcome: Outcome::Result(serde_json::to_value(&answer).unwrap()),
    })
    .unwrap();
    line.push(b'\n');
    for track in &answer.tracks {
        assert_eq!(track.error, None, "{}", track.path);
    }
    (answer, line.len())
}

fn timed(tracks: &[String], chromosome: &str, start: u32, end: u32) -> (SignalColumns, usize, f64) {
    let began = Instant::now();
    let (answer, bytes) = view(tracks, chromosome, start, end);
    (answer, bytes, began.elapsed().as_secs_f64())
}

fn spread(seconds: &[f64]) -> serde_json::Value {
    let mut sorted = seconds.to_vec();
    sorted.sort_by(f64::total_cmp);
    let at = |q: f64| sorted[((sorted.len() - 1) as f64 * q).round() as usize];
    serde_json::json!({
        "median": at(0.5),
        "p95": at(0.95),
        "slowest": sorted[sorted.len() - 1],
        "fastest": sorted[0],
    })
}

const R_SCRIPT: &str = r#"
suppressPackageStartupMessages(library(rtracklayer))
cat("R:", R.version.string, "\n")
cat("rtracklayer:", as.character(packageVersion("rtracklayer")), "\n")
cat("libraries:", .libPaths(), sep = "\n  ")
cat("\n")
tracks <- readLines("tracks.txt")
tracks <- tracks[nzchar(tracks)]
w <- read.delim("windows.tsv", colClasses = c("character", "numeric", "numeric", "integer"))
which <- GenomicRanges::GRanges(w$chromosome, IRanges::IRanges(w$start + 1, w$end))
for (i in seq_along(tracks)) {
  bw <- BigWigFile(tracks[i])
  for (type in c("mean", "max")) {
    began <- proc.time()[["elapsed"]]
    m <- suppressWarnings(summary(bw, which = which, size = 1360L, type = type, as = "matrix"))
    stopifnot(nrow(m) == nrow(w), ncol(m) == 1360L)
    writeBin(as.vector(t(m)), sprintf("r_%s_%d.f64", type, i - 1), size = 8, endian = "little")
    cat(sprintf("track %d %s: %.1f s\n", i - 1, type, proc.time()[["elapsed"]] - began))
  }
}
"#;

fn read_f64(path: &Path) -> Vec<f64> {
    std::fs::read(path)
        .unwrap()
        .as_chunks::<8>()
        .0
        .iter()
        .map(|eight| f64::from_le_bytes(*eight))
        .collect()
}

#[test]
#[ignore = "a measured trial on real tracks: see the file's notes"]
fn signal_trial() {
    let Some(out) = std::env::var_os("SANDHILL_SIGNAL_TRIAL").map(PathBuf::from) else {
        skips::test(skips::asked("the trial runs", "SANDHILL_SIGNAL_TRIAL"));
        return;
    };
    let list = std::env::var_os("SANDHILL_SIGNAL_TRIAL_TRACKS")
        .expect("SANDHILL_SIGNAL_TRIAL_TRACKS names the file listing the tracks");
    let tracks: Vec<String> = std::fs::read_to_string(&list)
        .unwrap()
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(str::to_owned)
        .collect();
    let mut report = serde_json::Map::new();
    let mut lines = String::new();

    // The first view, before anything else reads the tracks.
    let first = std::env::var("SANDHILL_SIGNAL_TRIAL_FIRST")
        .unwrap_or_else(|_| "chr19:50840000-50884000".into());
    let (chromosome, range) = first.split_once(':').unwrap();
    let (start, end) = range.split_once('-').unwrap();
    let (start, end): (u32, u32) = (start.parse().unwrap(), end.parse().unwrap());
    let (answer, first_bytes, first_seconds) = timed(&tracks, chromosome, start, end);
    let (_, _, again_seconds) = timed(&tracks, chromosome, start, end);
    std::fs::write(
        out.join("answer-first.json"),
        serde_json::to_vec(&answer).unwrap(),
    )
    .unwrap();
    report.insert(
        "first".into(),
        serde_json::json!({"view": first, "seconds": first_seconds, "bytes": first_bytes,
            "again_seconds": again_seconds,
            "levels": answer.tracks.iter().map(|t| t.level).collect::<Vec<_>>()}),
    );

    // What the tracks hold.
    let mut chromosomes = Vec::new();
    let mut files = Vec::new();
    for (i, path) in tracks.iter().enumerate() {
        let reader = bigtools::BigWigRead::open_file(path).unwrap();
        let levels: Vec<u32> = reader
            .info()
            .zoom_headers
            .iter()
            .map(|z| z.reduction_level)
            .collect();
        if i == 0 {
            chromosomes = reader
                .chroms()
                .iter()
                .filter(|c| primary(&c.name))
                .map(|c| (c.name.clone(), c.length))
                .collect();
            chromosomes.sort();
        }
        files.push(
            serde_json::json!({"track": i, "bytes": std::fs::metadata(path).unwrap().len(),
            "levels": levels, "chromosomes": reader.chroms().len()}),
        );
    }
    report.insert("tracks".into(), serde_json::Value::Array(files));

    // 1,000 windows, read twice.
    let picked = windows(&chromosomes);
    let mut table = String::from("chromosome\tstart\tend\tlevel\n");
    let mut means: Vec<Vec<f32>> =
        vec![Vec::with_capacity(WINDOWS * COLUMNS as usize); tracks.len()];
    let mut maxes = means.clone();
    let mut once = Vec::new();
    let mut twice = Vec::new();
    let mut biggest = 0;
    for (chromosome, start, end) in &picked {
        let (answer, bytes, seconds) = timed(&tracks, chromosome, *start, *end);
        assert_eq!(answer.columns, COLUMNS);
        once.push(seconds);
        biggest = biggest.max(bytes);
        let _ = writeln!(
            table,
            "{chromosome}\t{start}\t{end}\t{}",
            answer.tracks[0].level
        );
        for (t, track) in answer.tracks.iter().enumerate() {
            means[t].extend(decode_signal(&track.mean).unwrap());
            maxes[t].extend(decode_signal(&track.max).unwrap());
        }
    }
    for (chromosome, start, end) in &picked {
        twice.push(timed(&tracks, chromosome, *start, *end).2);
    }
    std::fs::write(out.join("windows.tsv"), &table).unwrap();
    let slowest = picked[once
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))
        .unwrap()
        .0]
        .clone();
    report.insert(
        "later".into(),
        serde_json::json!({"windows": WINDOWS, "columns": COLUMNS,
            "first_pass": spread(&once), "second_pass": spread(&twice),
            "slowest_window": format!("{}:{}-{}", slowest.0, slowest.1, slowest.2),
            "biggest_answer_bytes": biggest.max(first_bytes)}),
    );

    // Every column against rtracklayer's summary().
    if let Some(rscript) = std::env::var_os("SANDHILL_SIGNAL_TRIAL_RSCRIPT") {
        std::fs::write(out.join("tracks.txt"), tracks.join("\n") + "\n").unwrap();
        std::fs::write(out.join("trial.R"), R_SCRIPT).unwrap();
        let began = Instant::now();
        let run = std::process::Command::new(rscript)
            .args(["--no-save", "--no-restore", "trial.R"])
            .current_dir(&out)
            .output()
            .unwrap();
        eprintln!(
            "{}{}",
            String::from_utf8_lossy(&run.stdout),
            String::from_utf8_lossy(&run.stderr)
        );
        assert!(run.status.success(), "R failed");
        let r_seconds = began.elapsed().as_secs_f64();
        let mut compared = serde_json::Map::new();
        let mut worst: Vec<(f64, String)> = Vec::new();
        for (kind, ours) in [("mean", &means), ("max", &maxes)] {
            let (mut cells, mut both_empty, mut empty_differs, mut over, mut largest) =
                (0u64, 0u64, 0u64, 0u64, 0f64);
            for (t, ours) in ours.iter().enumerate() {
                let theirs = read_f64(&out.join(format!("r_{kind}_{t}.f64")));
                assert_eq!(theirs.len(), ours.len());
                for (k, (&a, &b)) in ours.iter().zip(&theirs).enumerate() {
                    cells += 1;
                    let a = f64::from(a);
                    if a.is_nan() && b.is_nan() {
                        both_empty += 1;
                        continue;
                    }
                    let (w, c) = (k / COLUMNS as usize, k % COLUMNS as usize);
                    let at = || {
                        let (chromosome, start, end) = &picked[w];
                        format!(
                            "{kind} track {t} {chromosome}:{start}-{end} column {c}: Sandhill {a}, rtracklayer {b}"
                        )
                    };
                    if a.is_nan() != b.is_nan() {
                        empty_differs += 1;
                        worst.push((f64::INFINITY, at()));
                        continue;
                    }
                    let differs = if b == 0.0 {
                        a.abs()
                    } else {
                        (a - b).abs() / b.abs()
                    };
                    largest = largest.max(differs);
                    if differs > 0.01 {
                        over += 1;
                    }
                    if differs > 1e-6 {
                        worst.push((differs, at()));
                    }
                }
            }
            compared.insert(
                kind.into(),
                serde_json::json!({"columns": cells, "both_empty": both_empty,
                    "one_empty": empty_differs, "over_1_percent": over, "largest_relative": largest}),
            );
        }
        worst.sort_by(|a, b| b.0.total_cmp(&a.0));
        worst.truncate(20);
        compared.insert("r_seconds".into(), r_seconds.into());
        compared.insert(
            "worst".into(),
            worst
                .into_iter()
                .map(|(_, at)| at)
                .collect::<Vec<_>>()
                .into(),
        );
        report.insert("rtracklayer".into(), serde_json::Value::Object(compared));
    }

    // The gene file from the run's annotation.
    if let Some(gtf) = std::env::var_os("SANDHILL_SIGNAL_TRIAL_GTF") {
        let file = out.join(signal::genes::FILE);
        let began = Instant::now();
        let made = signal::genes::make(Path::new(&gtf), &file).unwrap();
        let seconds = began.elapsed().as_secs_f64();
        let genes = signal::genes::read(&std::fs::read_to_string(&file).unwrap()).unwrap();
        let mut found = Vec::new();
        for name in ["KLK3", "TMPRSS2", "FKBP5", "NKX3-1"] {
            for gene in signal::genes::named(&genes, name) {
                found.push(format!(
                    "{} {} {}:{}-{} ({}, 0-based) {} {} exons, coding {:?}",
                    gene.name,
                    gene.id,
                    gene.chromosome,
                    gene.start,
                    gene.end,
                    gene.strand,
                    gene.transcript,
                    gene.exons.len(),
                    gene.coding
                ));
            }
        }
        let protein_coding = genes.iter().filter(|g| g.kind == "protein_coding").count();
        report.insert(
            "genes".into(),
            serde_json::json!({"seconds": seconds, "bytes": made.bytes, "genes": made.genes,
                "protein_coding": protein_coding, "found": found}),
        );
    }

    let report = serde_json::Value::Object(report);
    std::fs::write(
        out.join("report.json"),
        serde_json::to_vec_pretty(&report).unwrap(),
    )
    .unwrap();
    let verdict = |pass: bool| if pass { "pass" } else { "FAIL" };
    let later = &report["later"];
    let _ = writeln!(
        lines,
        "first view of {} tracks: {:.3} s ({}; line 2 s)",
        tracks.len(),
        first_seconds,
        verdict(first_seconds < 2.0)
    );
    for pass in ["first_pass", "second_pass"] {
        let slowest = later[pass]["slowest"].as_f64().unwrap();
        let _ = writeln!(
            lines,
            "later views, {pass}: median {:.4} s, p95 {:.4} s, slowest {:.4} s ({}; line 0.3 s)",
            later[pass]["median"].as_f64().unwrap(),
            later[pass]["p95"].as_f64().unwrap(),
            slowest,
            verdict(slowest < 0.3)
        );
    }
    let biggest = later["biggest_answer_bytes"].as_u64().unwrap();
    let _ = writeln!(
        lines,
        "biggest answer: {biggest} bytes ({}; line 200,000)",
        verdict(biggest < 200_000)
    );
    if let Some(r) = report.get("rtracklayer") {
        let mean = &r["mean"];
        let _ = writeln!(
            lines,
            "means against rtracklayer: {} columns, {} over 1%, {} empty on one side only, largest {:e} ({})",
            mean["columns"],
            mean["over_1_percent"],
            mean["one_empty"],
            mean["largest_relative"].as_f64().unwrap(),
            verdict(mean["over_1_percent"] == 0 && mean["one_empty"] == 0)
        );
    }
    if let Some(g) = report.get("genes") {
        let seconds = g["seconds"].as_f64().unwrap();
        let _ = writeln!(
            lines,
            "gene file: {:.1} s, {} bytes, {} genes ({}; line 180 s)",
            seconds,
            g["bytes"],
            g["genes"],
            verdict(seconds < 180.0)
        );
    }
    eprintln!("{}", serde_json::to_string_pretty(&report).unwrap());
    eprintln!("{lines}");
}
