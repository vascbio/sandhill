//! The Signal tab's `signal_read`, through a real daemon, on two million
//! bases of a public human track (ENCODE's K562, chrX; see
//! `fixtures/signal/README.md`), checked against the columns worked out
//! base by base from the text the track was written from. Reading files
//! needs no kernel. The gene file's maker runs on a piece of GENCODE 50.
mod common;

use std::io::Read;
use std::path::PathBuf;

use common::daemon::TestDaemon;
use sandhill_proto::{Call, SignalColumns, decode_signal};

const FROM: u32 = 48_000_000;
const TO: u32 = 50_000_000;
const CHR_X: u32 = 156_040_895;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/signal")
        .join(name)
}

/// Every base's value from `FROM` to `TO`, NaN where the track has none.
fn bases() -> Vec<f32> {
    let mut text = String::new();
    flate2::read::GzDecoder::new(
        std::fs::File::open(fixture("k562-chrX-48-50Mb.bedGraph.gz")).unwrap(),
    )
    .read_to_string(&mut text)
    .unwrap();
    let mut bases = vec![f32::NAN; (TO - FROM) as usize];
    for line in text.lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        let (start, end): (u32, u32) = (fields[1].parse().unwrap(), fields[2].parse().unwrap());
        let value: f32 = fields[3].parse().unwrap();
        for base in start..end {
            bases[(base - FROM) as usize] = value;
        }
    }
    bases
}

/// The values with data in `from..to`, clipped to the fixture's stretch.
fn inside(bases: &[f32], from: u32, to: u32) -> Vec<f32> {
    let (from, to) = (from.clamp(FROM, TO), to.clamp(FROM, TO));
    bases[(from - FROM) as usize..(to - FROM) as usize]
        .iter()
        .copied()
        .filter(|v| !v.is_nan())
        .collect()
}

fn edge(start: u32, end: u32, count: u32, i: u32) -> u32 {
    start + (u64::from(end - start) * u64::from(i) / u64::from(count)) as u32
}

async fn read(
    client: &sandhill_proto::client::Client,
    tracks: Vec<String>,
    chromosome: &str,
    start: u32,
    end: u32,
    columns: u32,
) -> sandhill_proto::client::Result<SignalColumns> {
    client
        .call(Call::SignalRead {
            tracks,
            chromosome: chromosome.into(),
            start,
            end,
            columns,
        })
        .await
}

#[tokio::test]
async fn signal_read_matches_the_track_base_by_base() {
    let dir = common::tempdir().unwrap();
    let daemon = TestDaemon::start(dir.path()).await;
    let client = daemon.client().await;
    let track = fixture("k562-chrX-48-50Mb.bigWig")
        .to_string_lossy()
        .into_owned();
    let bases = bases();

    // Close in, base by base: two thousand bases around GATA1's start, and
    // GATA1 with room on both sides (the plan's check, 44 kb).
    for (start, end) in [(48_786_000, 48_788_000), (48_762_000, 48_806_000)] {
        let answer = read(&client, vec![track.clone()], "chrX", start, end, 1_360)
            .await
            .unwrap();
        assert_eq!(
            (answer.start, answer.end, answer.columns),
            (start, end, 1_360)
        );
        let read = &answer.tracks[0];
        assert_eq!(read.error, None);
        assert_eq!(read.level, 0, "{start}-{end} is read base by base");
        assert_eq!(read.size, std::fs::metadata(&track).unwrap().len());
        assert!(read.mtime_ms > 0);
        let (means, maxes) = (
            decode_signal(&read.mean).unwrap(),
            decode_signal(&read.max).unwrap(),
        );
        assert_eq!(means.len(), 1_360);
        for i in 0..1_360 {
            let values = inside(
                &bases,
                edge(start, end, 1_360, i),
                edge(start, end, 1_360, i + 1),
            );
            let (mean, max) = (means[i as usize], maxes[i as usize]);
            if values.is_empty() {
                assert!(
                    mean.is_nan() && max.is_nan(),
                    "column {i} of {start}-{end} has no data"
                );
                continue;
            }
            let truth = values.iter().map(|v| f64::from(*v)).sum::<f64>() / values.len() as f64;
            let high = values.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            assert!(
                (f64::from(mean) - truth).abs() <= 1e-5 * truth.abs().max(1e-3),
                "column {i} of {start}-{end}: {mean} against {truth}"
            );
            assert_eq!(max, high, "column {i} of {start}-{end}");
        }
    }

    // Farther out the file's summary levels are read. A record split
    // between two columns counts in proportion, so a column's mean lies
    // between the lowest and highest value within a record's length of
    // it, and its highest is at least the column's own.
    for (start, end, columns, level) in [
        (48_700_000, 49_100_000, 500, 160),
        (FROM, TO, 1_360, 640),
        (0, CHR_X, 1_360, 40_960),
    ] {
        let answer = read(&client, vec![track.clone()], "chrX", start, end, columns)
            .await
            .unwrap();
        let read = &answer.tracks[0];
        assert_eq!(read.level, level, "{start}-{end} in {columns} columns");
        let (means, maxes) = (
            decode_signal(&read.mean).unwrap(),
            decode_signal(&read.max).unwrap(),
        );
        let mut drawn = 0;
        for i in 0..columns {
            let (from, to) = (
                edge(start, end, columns, i),
                edge(start, end, columns, i + 1),
            );
            let own = inside(&bases, from, to);
            let near = inside(&bases, from.saturating_sub(level), to.saturating_add(level));
            let (mean, max) = (means[i as usize], maxes[i as usize]);
            if mean.is_nan() {
                assert!(
                    own.is_empty() && max.is_nan(),
                    "column {i} of {start}-{end} lost its data"
                );
                continue;
            }
            drawn += 1;
            assert!(
                !near.is_empty(),
                "column {i} of {start}-{end} has data from nowhere"
            );
            let low = near.iter().copied().fold(f32::INFINITY, f32::min);
            let high = near.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            let slack = 1e-4 * high.abs().max(1.0);
            assert!(
                mean >= low - slack && mean <= high + slack,
                "column {i}: {mean} not in {low}..{high}"
            );
            assert!(
                max <= high + slack,
                "column {i}: highest {max} above {high}"
            );
            if let Some(own_high) = own.iter().copied().reduce(f32::max) {
                assert!(
                    max >= own_high - slack,
                    "column {i}: highest {max} below {own_high}"
                );
            }
        }
        assert!(drawn > 0);
    }

    // A window narrower than the columns asked for gets a column a base.
    let answer = read(
        &client,
        vec![track.clone()],
        "chrX",
        48_786_000,
        48_786_100,
        1_360,
    )
    .await
    .unwrap();
    assert_eq!(answer.columns, 100);
    assert_eq!(decode_signal(&answer.tracks[0].mean).unwrap().len(), 100);
}

#[tokio::test]
async fn a_track_that_cannot_be_read_does_not_stop_the_others() {
    let dir = common::tempdir().unwrap();
    let daemon = TestDaemon::start(dir.path()).await;
    let client = daemon.client().await;
    let track = fixture("k562-chrX-48-50Mb.bigWig")
        .to_string_lossy()
        .into_owned();
    let gone = dir
        .path()
        .join("gone.bigWig")
        .to_string_lossy()
        .into_owned();
    let text = dir.path().join("notes.bigWig");
    std::fs::write(&text, "not a track").unwrap();
    let text = text.to_string_lossy().into_owned();

    let answer = read(
        &client,
        vec![gone.clone(), track.clone(), text.clone()],
        "chrX",
        48_786_000,
        48_788_000,
        200,
    )
    .await
    .unwrap();
    assert_eq!(answer.tracks.len(), 3);
    assert_eq!(answer.tracks[0].path, gone);
    assert_eq!(
        answer.tracks[0].error.as_deref(),
        Some("This track's file isn't there any more.")
    );
    assert_eq!(answer.tracks[1].error, None);
    assert_eq!(decode_signal(&answer.tracks[1].mean).unwrap().len(), 200);
    assert_eq!(
        answer.tracks[2].error.as_deref(),
        Some("This file isn't a bigWig track.")
    );

    // A chromosome the track has no data on is empty, not a fault.
    let answer = read(&client, vec![track.clone()], "chr1", 0, 1_000_000, 100)
        .await
        .unwrap();
    assert_eq!(answer.tracks[0].error, None);
    assert!(
        decode_signal(&answer.tracks[0].mean)
            .unwrap()
            .iter()
            .all(|v| v.is_nan())
    );

    // A window with nothing in it is refused, and so are too many columns.
    let empty = read(&client, vec![track.clone()], "chrX", 100, 100, 10).await;
    assert!(empty.unwrap_err().to_string().contains("empty"));
    let wide = read(&client, vec![track], "chrX", 0, 1_000_000, 100_000).await;
    assert!(wide.unwrap_err().to_string().contains("columns"));
}

#[test]
fn the_gene_file_from_a_piece_of_gencode() {
    use sandhill_daemon::signal::genes;
    let dir = common::tempdir().unwrap();
    let out = dir.path().join(genes::FILE);
    let made = genes::make(&fixture("gencode50-klk3-klk2-nkx3-1.gtf.gz"), &out).unwrap();
    assert_eq!(made.genes, 3);
    let text = std::fs::read_to_string(&out).unwrap();
    assert_eq!(made.bytes, text.len() as u64);
    let genes = genes::read(&text).unwrap();
    // Sorted by chromosome, then start: chr19's KLK3 and KLK2, then chr8.
    let names: Vec<&str> = genes.iter().map(|gene| gene.name.as_str()).collect();
    assert_eq!(names, ["KLK3", "KLK2", "NKX3-1"]);

    // The places are the annotation's gene lines, 0-based; the drawn
    // transcript is each gene's MANE Select, with its exons and its
    // coding part to the end of the stop codon (worked out from the
    // lines with awk when the fixture was made).
    let klk3 = genes::named(&genes, "klk3")[0];
    assert_eq!(
        (klk3.chromosome.as_str(), klk3.start, klk3.end, klk3.strand),
        ("chr19", 50_854_914, 50_860_767, '+')
    );
    assert_eq!(
        (klk3.id.as_str(), klk3.kind.as_str()),
        ("ENSG00000142515.17", "protein_coding")
    );
    assert_eq!(klk3.transcript, "ENST00000326003.7");
    assert_eq!(
        klk3.exons,
        vec![
            (50_854_914, 50_855_001),
            (50_856_239, 50_856_399),
            (50_858_028, 50_858_315),
            (50_858_458, 50_858_595),
            (50_859_971, 50_860_764),
        ]
    );
    assert_eq!(klk3.coding, Some((50_854_955, 50_860_127)));
    let nkx = genes::named(&genes, "NKX3-1")[0];
    assert_eq!(
        (nkx.chromosome.as_str(), nkx.start, nkx.end, nkx.strand),
        ("chr8", 23_678_696, 23_682_953, '-')
    );
    assert_eq!(nkx.transcript, "ENST00000380871.5");
    assert_eq!(
        nkx.exons,
        vec![(23_678_696, 23_681_639), (23_682_603, 23_682_938)]
    );
    assert_eq!(nkx.coding, Some((23_681_220, 23_682_889)));
    let klk2 = genes::named(&genes, "KLK2")[0];
    assert_eq!(klk2.transcript, "ENST00000325321.8");
    assert_eq!(klk2.coding, Some((50_873_473, 50_878_559)));
}

/// The test file's summary records agree with the text it was written
/// from: each record's bases with data, sum and highest value. (bigtools
/// 0.5.8's own writer, which Sandhill doesn't use, gives the stretch
/// after a gap the gap's bases in its summaries; the test file has no
/// gap inside its two million bases, so it is free of that.)
#[test]
fn the_test_files_summaries_agree_with_its_text() {
    let bases = bases();
    let mut reader = bigtools::BigWigRead::open_file(fixture("k562-chrX-48-50Mb.bigWig")).unwrap();
    let levels: Vec<u32> = reader
        .info()
        .zoom_headers
        .iter()
        .map(|zoom| zoom.reduction_level)
        .collect();
    assert_eq!(levels.len(), 8);
    for level in levels {
        let mut records = 0;
        for record in reader.get_zoom_interval("chrX", FROM, TO, level).unwrap() {
            let record = record.unwrap();
            if record.end <= FROM || record.start >= TO {
                continue;
            }
            records += 1;
            let values = inside(&bases, record.start, record.end);
            assert_eq!(
                record.summary.bases_covered,
                values.len() as u64,
                "level {level}, {}-{}",
                record.start,
                record.end
            );
            let sum: f64 = values.iter().map(|v| f64::from(*v)).sum();
            let high = values.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            assert!(
                (record.summary.sum - sum).abs() <= 1e-4 * sum.abs().max(1.0),
                "level {level}, {}-{}: sum {} against {sum}",
                record.start,
                record.end,
                record.summary.sum
            );
            assert_eq!(record.summary.max_val, f64::from(high), "level {level}");
        }
        assert!(records > 0, "level {level}");
    }
}
