//! The Signal tab's `signal_read`, through a real daemon, on two million
//! bases of a public human track (ENCODE's K562, chrX; see
//! `fixtures/signal/README.md`), checked against the columns worked out
//! base by base from the text the track was written from. Reading files
//! needs no kernel. The gene file's maker runs on a piece of GENCODE 50.
use crate::common;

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

/// A Bulk ATAC-seq analysis on record with one group track (the K562
/// stretch), its open regions, and a release folder holding a piece of
/// GENCODE 50's annotation as the run's.
fn atac_analysis(root: &std::path::Path) -> (PathBuf, PathBuf) {
    let project = root.join("project");
    let release = root.join("references/human-50");
    let track = "results/pipeline/bwa/merged_replicate/bigwig/K562.mRp.clN.bigWig";
    std::fs::create_dir_all(project.join(track).parent().unwrap()).unwrap();
    std::fs::copy(fixture("k562-chrX-48-50Mb.bigWig"), project.join(track)).unwrap();
    std::fs::create_dir_all(project.join("results/peaks")).unwrap();
    std::fs::write(
        project.join("results/peaks/regions.bed"),
        "chrX\t48786100\t48786700\tchrX:48786101-48786700\t0\t.\t300\t301\n\
         chrX\t48786800\t48787200\tchrX:48786801-48787200\t0\t.\t200\t201\n\
         chrX\t49000000\t49000500\tchrX:49000001-49000500\t0\t.\t250\t251\n",
    )
    .unwrap();
    let gtf = release.join("atacseq/genes.on_assembly.gtf.gz");
    std::fs::create_dir_all(gtf.parent().unwrap()).unwrap();
    std::fs::copy(fixture("gencode50-klk3-klk2-nkx3-1.gtf.gz"), &gtf).unwrap();
    let outputs = serde_json::json!({
        "regions": "results/peaks/regions.bed",
        "library_sizes": null,
        "region_count": 3,
        "peaks": [],
        "tracks": [{
            "path": track,
            "label": "Group track",
            "sample": null,
            "group": "K562",
            "bytes": 1,
        }],
        "ataqv_report": null,
        "genome": null,
    });
    let atac = serde_json::json!({
        "bwa_index": null,
        "bwa_version": "0.7.18",
        "bwa_built_here": false,
        "reference_files": [{
            "label": "Filtered annotation",
            "path": gtf.to_string_lossy(),
            "source": "gencode.v50.chr_patch_hapl_scaff.annotation.gtf.gz",
            "sha256": null,
            "bytes": null,
            "ready": true,
        }],
        "macs_gsize": 2_700_000_000u64,
        "mito_name": "chrM",
        "samples": [],
        "group_tracks_skipped": false,
        "outputs": outputs,
    });
    let reference = serde_json::json!({
        "organism": "human",
        "release": "50",
        "genome": "GRCh38.p14",
        "index": "full",
        "folder": release.to_string_lossy(),
        "salmon_version": "",
    });
    let pipeline = serde_json::json!({
        "name": "nf-core/atacseq",
        "release": "2.1.2",
        "commit": "0000000",
        "nextflow_version": "25.04.0",
        "java_version": "21",
        "container": null,
        "reference": reference,
        "gencode": true,
        "star_index": null,
        "star_built_here": false,
        "counts": null,
        "samples": [],
        "atac": atac,
    });
    let record = serde_json::json!({
        "version": 1,
        "kind": "bulk-atacseq",
        "name": "project",
        "inputs": [],
        "steps": [],
        "reads": {
            "selection": {"organism": "human", "samples": []},
            "reference": null,
            "tools": [],
            "temporary_bytes": 0,
            "pipeline": pipeline,
        },
    });
    std::fs::create_dir_all(project.join(".sandhill")).unwrap();
    std::fs::write(
        project.join(".sandhill/analysis.json"),
        serde_json::to_vec_pretty(&record).unwrap(),
    )
    .unwrap();
    (project, release)
}

#[tokio::test]
async fn an_atac_analysis_describes_its_tracks_genes_and_open_regions() {
    use sandhill_proto::{
        SIGNAL_GENE_DIR, SignalDescription, SignalFound, SignalGenes, SignalRegions,
    };
    let dir = common::tempdir().unwrap();
    let (project, release) = atac_analysis(dir.path());
    let daemon = TestDaemon::start(dir.path()).await;
    let client = daemon.client().await;
    let path = project.to_string_lossy().into_owned();

    let described: SignalDescription = client
        .call(Call::SignalDescribe {
            project: path.clone(),
        })
        .await
        .unwrap();
    assert_eq!(described.tracks.len(), 1);
    assert_eq!(described.tracks[0].group, "K562");
    assert!(described.tracks[0].path.starts_with(&path));
    assert!(
        described
            .chromosomes
            .iter()
            .any(|c| c.name == "chrX" && c.length == CHR_X)
    );
    assert_eq!(described.genome, "GRCh38");
    assert_eq!(described.genes.annotation, "GENCODE 50");
    assert!(!described.genes.ready, "made on first use, not before");
    let regions = described.regions.clone().unwrap();

    // Typing a gene makes the gene file once, with the reference.
    let found: Vec<SignalFound> = client
        .call(Call::SignalFindGene {
            project: path.clone(),
            text: "klk".into(),
        })
        .await
        .unwrap();
    let names: Vec<&str> = found.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["KLK2", "KLK3"]);
    assert_eq!(
        (found[1].chromosome.as_str(), found[1].start, found[1].end),
        ("chr19", 50_854_914, 50_860_767)
    );
    let kept = release.join(SIGNAL_GENE_DIR);
    assert!(kept.join("genes.tsv").is_file() && kept.join("genes.json").is_file());
    let described: SignalDescription = client
        .call(Call::SignalDescribe {
            project: path.clone(),
        })
        .await
        .unwrap();
    assert!(described.genes.ready);

    // KLK3 with its five exons, in the plan's view.
    let genes: SignalGenes = client
        .call(Call::SignalGenes {
            project: path.clone(),
            chromosome: "chr19".into(),
            start: 50_840_000,
            end: 50_884_000,
            coding_only: false,
        })
        .await
        .unwrap();
    let klk3 = genes.genes.iter().find(|g| g.name == "KLK3").unwrap();
    assert_eq!(klk3.strand, "+");
    assert_eq!(klk3.exons.len(), 5);
    assert!(klk3.coding.is_some());
    assert!(!genes.more);

    // The open regions; far out, neighbours closer than a column join.
    let close: SignalRegions = client
        .call(Call::SignalRegions {
            path: regions.clone(),
            chromosome: "chrX".into(),
            start: 48_762_000,
            end: 48_806_000,
            columns: 1_360,
        })
        .await
        .unwrap();
    assert_eq!(
        close.regions,
        [(48_786_100, 48_786_700), (48_786_800, 48_787_200)]
    );
    let far: SignalRegions = client
        .call(Call::SignalRegions {
            path: regions,
            chromosome: "chrX".into(),
            start: 0,
            end: CHR_X,
            columns: 1_360,
        })
        .await
        .unwrap();
    assert_eq!(far.total, 3);
    assert_eq!(far.regions.len(), 2, "the two 100 bases apart are one");
}

/// Find changed regions' step on record in `project`, its results table
/// written with `rows` (`region_id`, nearest gene, place, log2 fold
/// change, adjusted p), made-up numbers on human chromosomes.
fn changed_step(project: &std::path::Path, rows: &[(&str, &str, &str, f64, &str)]) {
    let table = "region_counts_deseq2_R1881_vs_Vehicle";
    let mut csv = String::from(
        "\"region_id\",\"nearest_gene\",\"nearest_gene_id\",\"distance_to_start\",\"place\",\"baseMean\",\"log2FoldChange\",\"lfcSE\",\"stat\",\"pvalue\",\"padj\"\n",
    );
    for (id, gene, place, fold, padj) in rows {
        csv.push_str(&format!(
            "\"{id}\",\"{gene}\",\"ENSG0\",-100,\"{place}\",50,{fold},0.2,3,1e-5,{padj}\n"
        ));
    }
    std::fs::write(project.join(format!("results/{table}.csv")), csv).unwrap();
    let path = project.join(".sandhill/analysis.json");
    let mut record: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let factor = serde_json::json!({
        "name": "Group", "levels": ["Vehicle", "R1881"],
        "assignments": [["V1", "Vehicle"], ["R1", "R1881"]],
    });
    record["steps"] = serde_json::json!([{
        "id": "changed",
        "status": "done",
        "outputs": [format!("results/{table}.csv")],
        "requests": [
            {"action": "differential", "table": "region_counts", "settings": {
                "method": "deseq2",
                "design": {"formula": "~ Group", "factors": [factor]},
                "gene": "region_id", "label": "nearest_gene",
                "samples": ["R1", "V1"],
                "cutoffs": {"padj": 0.05, "lfc": 1.0},
                "outputs": [{"name": table, "comparison": {"higher": "R1881", "lower": "Vehicle"},
                             "contrast": {"kind": "levels", "factor": "Group", "higher": "R1881", "lower": "Vehicle"}}],
                "normalized": "region_counts_deseq2_normalized",
                "directory": "results",
            }},
        ],
    }]);
    std::fs::write(&path, serde_json::to_vec_pretty(&record).unwrap()).unwrap();
}

#[tokio::test]
async fn an_atac_analysis_lists_its_changed_regions() {
    use sandhill_proto::{
        SignalChangeFilter, SignalChangeOrder, SignalChangedPage, SignalChangedRegions,
    };
    let dir = common::tempdir().unwrap();
    let (project, _) = atac_analysis(dir.path());
    let daemon = TestDaemon::start(dir.path()).await;
    let client = daemon.client().await;
    let path = project.to_string_lossy().into_owned();
    let page = |filter, order, offset, find: Option<&str>| Call::SignalChanged {
        project: path.clone(),
        filter,
        order,
        offset,
        limit: 2,
        find: find.map(str::to_owned),
    };

    // Before Find changed regions has run, there is nothing to list.
    let before: SignalChangedPage = client
        .call(page(
            SignalChangeFilter::All,
            SignalChangeOrder::Biggest,
            0,
            None,
        ))
        .await
        .unwrap();
    assert!(!before.ran);

    changed_step(
        &project,
        &[
            (
                "chr6:35601205-35601988",
                "FKBP5",
                "Other intron",
                3.5,
                "3e-212",
            ),
            (
                "chr19:50850403-50851090",
                "KLK3",
                "Between genes",
                3.27,
                "1e-187",
            ),
            (
                "chr4:68566311-68566902",
                "UGT2B17",
                "Promoter",
                -2.76,
                "8e-131",
            ),
            (
                "chr21:41544301-41545030",
                "TMPRSS2",
                "Between genes",
                3.0,
                "6e-164",
            ),
            ("chr1:1001-1500", "A", "Promoter", 0.5, "1e-9"),
            ("chr1:2001-2500", "B", "Promoter", 2.0, "NA"),
        ],
    );
    let first: SignalChangedPage = client
        .call(page(
            SignalChangeFilter::All,
            SignalChangeOrder::Biggest,
            0,
            Some("chr19:50850403-50851090"),
        ))
        .await
        .unwrap();
    assert!(first.ran);
    assert_eq!(
        (first.higher.as_str(), first.lower.as_str()),
        ("R1881", "Vehicle")
    );
    assert_eq!((first.opened, first.closed, first.total), (3, 1, 4));
    let genes: Vec<&str> = first.rows.iter().map(|r| r.gene.as_str()).collect();
    assert_eq!(genes, ["FKBP5", "KLK3"], "biggest change first");
    assert_eq!(first.found, Some(1));
    assert_eq!(
        (
            first.rows[1].chromosome.as_str(),
            first.rows[1].start,
            first.rows[1].end
        ),
        ("chr19", 50_850_402, 50_851_090)
    );
    let certain: SignalChangedPage = client
        .call(page(
            SignalChangeFilter::Opened,
            SignalChangeOrder::Certain,
            1,
            None,
        ))
        .await
        .unwrap();
    let genes: Vec<&str> = certain.rows.iter().map(|r| r.gene.as_str()).collect();
    assert_eq!(
        genes,
        ["KLK3", "TMPRSS2"],
        "most certain first, opened only"
    );

    let row: SignalChangedRegions = client
        .call(Call::SignalChangedIn {
            project: path.clone(),
            chromosome: "chr4".into(),
            start: 68_500_000,
            end: 68_600_000,
            columns: 1_360,
        })
        .await
        .unwrap();
    assert_eq!(row.total, 1);
    assert!(!row.regions[0].opened);

    // KLK3 searched (Juanjose, 2026-12-14): its enhancer 3.8 kb before it,
    // given to it by Nearby genes; TMPRSS2's region and other genes' are
    // not KLK3's.
    let near: SignalChangedPage = client
        .call(Call::SignalChangedNear {
            project: path.clone(),
            gene: "KLK3".into(),
            chromosome: "chr19".into(),
            start: 50_854_914,
            end: 50_860_764,
        })
        .await
        .unwrap();
    assert!(near.ran);
    assert_eq!(near.total, 1);
    assert_eq!(
        (near.rows[0].id.as_str(), near.rows[0].gene.as_str()),
        ("chr19:50850403-50851090", "KLK3")
    );
    let none: SignalChangedPage = client
        .call(Call::SignalChangedNear {
            project: path.clone(),
            gene: "GAPDH".into(),
            chromosome: "chr12".into(),
            start: 6_534_516,
            end: 6_538_374,
        })
        .await
        .unwrap();
    assert_eq!((none.total, none.rows.len()), (0, 0));

    // Run again with another result: the list follows.
    changed_step(
        &project,
        &[(
            "chr19:50850403-50851090",
            "KLK3",
            "Between genes",
            1.2,
            "0.01",
        )],
    );
    let again: SignalChangedPage = client
        .call(page(
            SignalChangeFilter::All,
            SignalChangeOrder::Biggest,
            0,
            None,
        ))
        .await
        .unwrap();
    assert_eq!((again.opened, again.closed, again.total), (1, 0, 1));
}

#[tokio::test]
async fn copy_the_tracks_lists_every_file_and_writes_the_changed_regions() {
    use sandhill_proto::{
        SIGNAL_BROWSER_DIR, SIGNAL_CLOSED_BED, SIGNAL_OPEN_BED, SIGNAL_OPENED_BED, SignalCopy,
        SignalCopyKind,
    };
    let dir = common::tempdir().unwrap();
    let (project, _) = atac_analysis(dir.path());
    let daemon = TestDaemon::start(dir.path()).await;
    let client = daemon.client().await;
    let path = project.to_string_lossy().into_owned();
    let list = || Call::SignalCopy {
        project: path.clone(),
        write: false,
    };
    let press = || Call::SignalCopy {
        project: path.clone(),
        write: true,
    };

    // Before Find changed regions: the track and the open regions.
    let before: SignalCopy = client.call(list()).await.unwrap();
    assert_eq!(before.name, "project");
    assert_eq!(before.genome, "GRCh38.p14");
    assert!(before.higher.is_none());
    let kinds: Vec<SignalCopyKind> = before.files.iter().map(|f| f.kind).collect();
    assert_eq!(kinds, [SignalCopyKind::Track, SignalCopyKind::OpenRegions]);
    let track = &before.files[0];
    assert_eq!(track.name, "K562.mRp.clN.bigWig");
    assert_eq!(track.group.as_deref(), Some("K562"));
    assert_eq!(
        track.bytes,
        std::fs::metadata(fixture("k562-chrX-48-50Mb.bigWig"))
            .unwrap()
            .len(),
        "the size now, not the record's"
    );
    assert_eq!(before.files[1].name, SIGNAL_OPEN_BED);
    assert_eq!(before.files[1].regions, Some(3));
    assert!(!project.join(SIGNAL_BROWSER_DIR).exists());

    changed_step(
        &project,
        &[
            ("chrX:48786101-48786700", "GATA1", "Promoter", 3.1, "1e-40"),
            (
                "chrX:48786801-48787200",
                "GATA1",
                "First intron",
                2.2,
                "1e-20",
            ),
            (
                "chr4:68566311-68566902",
                "UGT2B17",
                "Promoter",
                -2.76,
                "8e-131",
            ),
            ("chr1:1001-1500", "A", "Promoter", 0.5, "1e-9"),
        ],
    );
    // The review lists the changed regions with the sizes they will have
    // and writes nothing into the analysis, so Cancel leaves it as it was.
    let reviewed: SignalCopy = client.call(list()).await.unwrap();
    assert_eq!(
        (reviewed.higher.as_deref(), reviewed.lower.as_deref()),
        (Some("R1881"), Some("Vehicle"))
    );
    assert!(
        !project.join(SIGNAL_BROWSER_DIR).exists(),
        "the review writes nothing"
    );
    // Copy the Tracks writes them, with exactly the sizes reviewed.
    let after: SignalCopy = client.call(press()).await.unwrap();
    assert_eq!(after, reviewed);
    let opened = after
        .files
        .iter()
        .find(|f| f.kind == SignalCopyKind::Opened)
        .unwrap();
    let closed = after
        .files
        .iter()
        .find(|f| f.kind == SignalCopyKind::Closed)
        .unwrap();
    assert_eq!((opened.regions, closed.regions), (Some(2), Some(1)));
    assert_eq!(opened.name, SIGNAL_OPENED_BED);
    let written = std::fs::read_to_string(&opened.path).unwrap();
    assert_eq!(
        written,
        "chrX\t48786100\t48786700\tGATA1\nchrX\t48786800\t48787200\tGATA1\n"
    );
    assert_eq!(opened.bytes, written.len() as u64);
    assert_eq!(
        std::fs::read_to_string(project.join(SIGNAL_BROWSER_DIR).join(SIGNAL_CLOSED_BED)).unwrap(),
        "chr4\t68566310\t68566902\tUGT2B17\n"
    );

    // A track whose file is gone is said, not copied short.
    std::fs::remove_file(&track.path).unwrap();
    let gone = client.call::<SignalCopy>(list()).await.unwrap_err();
    assert!(format!("{gone}").contains("K562's track isn't there any more"));
}

#[tokio::test]
async fn the_gene_file_has_its_storage_row_and_can_be_removed() {
    use sandhill_proto::{
        PipelineStorage, PipelineStorageItem, ReadsReferences, SIGNAL_GENE_DIR, SignalFound,
    };
    let dir = common::tempdir().unwrap();
    let (project, release) = atac_analysis(dir.path());
    // The release is a managed one in the device's reference folder.
    std::fs::write(release.join(".sandhill-reference"), "GENCODE").unwrap();
    let daemon = TestDaemon::start(dir.path()).await;
    let client = daemon.client().await;
    let path = project.to_string_lossy().into_owned();
    let _: ReadsReferences = client
        .call(Call::SetReadsReferenceFolder {
            folder: Some(release.parent().unwrap().to_string_lossy().into_owned()),
        })
        .await
        .unwrap();
    let _: serde_json::Value = client
        .call(Call::OpenProject { path: path.clone() })
        .await
        .unwrap();

    let none: PipelineStorage = client.call(Call::PipelineStorage).await.unwrap();
    assert!(none.gene_files.is_empty(), "nothing before it is made");
    let _: Vec<SignalFound> = client
        .call(Call::SignalFindGene {
            project: path.clone(),
            text: "KLK3".into(),
        })
        .await
        .unwrap();
    let listed: PipelineStorage = client.call(Call::PipelineStorage).await.unwrap();
    let [row] = listed.gene_files.as_slice() else {
        panic!("one gene file: {:?}", listed.gene_files);
    };
    let folder = release.canonicalize().unwrap().join(SIGNAL_GENE_DIR);
    assert_eq!(row.folder, folder.to_string_lossy());
    assert_eq!(row.label, "GENCODE 50");
    assert_eq!(
        row.bytes,
        std::fs::metadata(folder.join("genes.tsv")).unwrap().len()
    );
    assert!(!row.making);
    let users: Vec<&str> = row.analyses.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(users, ["project"]);

    // Only a gene file Sandhill kept is removed.
    let other = client
        .call::<PipelineStorage>(Call::RemovePipelineStorage {
            item: PipelineStorageItem::GeneFile {
                folder: release.join("atacseq").to_string_lossy().into_owned(),
            },
        })
        .await
        .unwrap_err();
    assert!(format!("{other}").contains("isn't a gene file Sandhill kept"));
    assert!(release.join("atacseq/genes.on_assembly.gtf.gz").is_file());

    let after: PipelineStorage = client
        .call(Call::RemovePipelineStorage {
            item: PipelineStorageItem::GeneFile {
                folder: row.folder.clone(),
            },
        })
        .await
        .unwrap();
    assert!(after.gene_files.is_empty());
    assert!(!folder.exists());
    // The next gene typed makes it again.
    let found: Vec<SignalFound> = client
        .call(Call::SignalFindGene {
            project: path.clone(),
            text: "KLK3".into(),
        })
        .await
        .unwrap();
    assert_eq!(found[0].name, "KLK3");
    assert!(folder.join("genes.tsv").is_file());
}
