//! The FASTQ steps' words against the approved wording, with the
//! background program's real numbers (the plan's measurements and the
//! fixture's six small samples).

use sandhill_proto::{
    PlannedPackage, ReadsExcluded, ReadsFile, ReadsFound, ReadsIndex, ReadsLane, ReadsLayout,
    ReadsOptions, ReadsOrganism, ReadsPlan, ReadsReferencePlan, ReadsReferenceUsed, ReadsRunState,
    ReadsSample, ReadsSampleProgress, ReadsSampleStage, ReadsSelection, ReadsSpace, ReadsStage,
    ReadsToolsPlan, ReadsToolsState, ReadsTransfer,
};

use super::*;

const GIB: u64 = 1 << 30;

fn file(path: &str, bytes: u64) -> ReadsFile {
    ReadsFile {
        path: path.into(),
        bytes,
    }
}

fn paired(name: &str, folder: &str, bytes: u64) -> ReadsSample {
    ReadsSample {
        sample_name: None,
        kit: None,
        expected_cells: None,
        name: name.into(),
        included: true,
        lanes: vec![ReadsLane {
            run: None,
            lane: String::new(),
            read1: file(&format!("{folder}/{name}_R1_001.fastq.gz"), bytes / 2),
            read2: Some(file(&format!("{folder}/{name}_R2_001.fastq.gz"), bytes / 2)),
        }],
        experiment: None,
    }
}

fn single(name: &str, folder: &str, bytes: u64) -> ReadsSample {
    ReadsSample {
        sample_name: None,
        kit: None,
        expected_cells: None,
        name: name.into(),
        included: true,
        lanes: vec![ReadsLane {
            run: None,
            lane: String::new(),
            read1: file(&format!("{folder}/{name}.fastq.gz"), bytes),
            read2: None,
        }],
        experiment: None,
    }
}

/// The drawing's study: 12 paired-end samples of 4.8 GB each, 57.6 GB in
/// all.
fn run42() -> Vec<ReadsSample> {
    (1..=6)
        .map(|i| format!("WT_{i}"))
        .chain((1..=6).map(|i| format!("KO_{i}")))
        .map(|name| paired(&name, "/data/run42", 4_800_000_000))
        .collect()
}

pub(crate) fn package(name: &str, version: &str, source: &str) -> PlannedPackage {
    PlannedPackage {
        name: name.into(),
        spec: format!("{}={version}", name.to_ascii_lowercase()),
        source: source.into(),
        version: Some(version.into()),
    }
}

/// A plan as the background program gives it on this Mac (64 GB, 20
/// cores): tools and the human full index both new.
pub(crate) fn plan(memory: u64, cores: u32, index: ReadsIndex) -> ReadsPlan {
    let folder = format!(
        "/Users/someone/.sandhill/references/human-50/{}-salmon-2.12.0",
        index.name()
    );
    ReadsPlan {
        barcode_lists: Vec::new(),
        review: Some("review".into()),
        options: ReadsOptions::default(),
        device_cores: cores,
        memory_bytes: Some(memory),
        minimum_cores: 4,
        minimum_memory_bytes: 16_000_000_000,
        full_index_memory_bytes: 32_000_000_000,
        cores_to_use: cores.saturating_sub(2).clamp(4, 16),
        scheduler: None,
        tools: ReadsToolsPlan {
            name: "sandhill-rnaseq".into(),
            folder: "/Users/someone/.sandhill/environment/reads-tools/conda/envs/sandhill-rnaseq"
                .into(),
            tool: "Micromamba".into(),
            state: ReadsToolsState::NotInstalled,
            packages: vec![
                package("fastp", "1.4.0", "bioconda"),
                package("Salmon", "2.12.0", "bioconda"),
                package("MultiQC", "1.35", "bioconda"),
                package("tximport", "1.38.2", "bioconda"),
            ],
            download_bytes: 462_300_000,
            installed_bytes: 2_110_000_000,
            steps: Vec::new(),
        },
        reference: ReadsReferencePlan {
            reference: ReadsReferenceUsed {
                organism: ReadsOrganism::Human,
                release: "50".into(),
                genome: "GRCh38.p14".into(),
                index,
                folder,
                salmon_version: "2.12.0".into(),
                origin: Default::default(),
            },
            ready: false,
            files: Vec::new(),
            copy_bytes: 0,
            download_bytes: if index == ReadsIndex::Full {
                1_157_912_228
            } else {
                312_277_200
            },
            build_bytes: if index == ReadsIndex::Full {
                22_000_000_000
            } else {
                4_700_000_000
            },
            build_seconds: if index == ReadsIndex::Full { 186 } else { 11 },
            note: String::new(),
        },
        space: vec![ReadsSpace {
            path: "/Users/someone/Documents/pilot".into(),
            purposes: vec![
                "Analysis and trimmed reads".into(),
                "Read-counting tools".into(),
                "GENCODE reference".into(),
            ],
            free_bytes: 412_000_000_000,
            reserve_bytes: 20_000_000_000,
            needed_bytes: 27_000_000_000,
            enough: true,
        }],
        download_bytes: 1_620_212_228,
        estimated_seconds: Some(3 * 3600 + 120),
        problems: Vec::new(),
        script: "#!/bin/bash\n".into(),
    }
}

fn mac() -> Device<'static> {
    Device {
        label: "This Mac",
        mac: true,
    }
}

fn server() -> Device<'static> {
    Device {
        label: "lab-server",
        mac: false,
    }
}

#[test]
fn the_found_line_reads_as_drawn() {
    let samples = run42();
    assert_eq!(
        summary(&samples, "/data/run42"),
        "12 samples, paired-end, 57.6 GB, in /data/run42"
    );
    let mut found = ReadsFound {
        folder: "/data/run42".into(),
        samples,
        excluded: vec![
            ReadsExcluded {
                file: file("/data/run42/Undetermined_S0_R1_001.fastq.gz", 1),
                reason: "The sequencer did not assign it to a sample.".into(),
            },
            ReadsExcluded {
                file: file("/data/run42/Undetermined_S0_R2_001.fastq.gz", 1),
                reason: "The sequencer did not assign it to a sample.".into(),
            },
        ],
        layout: ReadsLayout::PairedEnd,
        bytes: 57_600_000_000,
    };
    assert_eq!(
        found_detail(&found),
        "24 FASTQ files; 2 set aside (Undetermined), shown in the first step."
    );
    found.excluded[1].file.path = "/data/run42/KO_1_I1_001.fastq.gz".into();
    assert_eq!(
        found_detail(&found),
        "24 FASTQ files; 2 set aside, shown in the first step."
    );
    found.excluded.clear();
    assert_eq!(found_detail(&found), "24 FASTQ files.");
    assert_eq!(
        aside_reason(&ReadsExcluded {
            file: file("/x/Undetermined_S0_R1_001.fastq.gz", 1),
            reason: "The sequencer did not assign it to a sample.".into(),
        }),
        " · the sequencer did not assign it to a sample"
    );
    assert_eq!(
        looking("/data/run42"),
        "Looking for FASTQ files in /data/run42 and the two folders below it…"
    );
    assert_eq!(
        nothing_found("/data/run41"),
        "No FASTQ files in /data/run41 or the two folders below it. Sandhill looks for .fastq.gz, .fq.gz, .fastq and .fq."
    );
}

/// The fixture's six samples: one of them single-end, about 2,000 read
/// pairs each.
#[test]
fn a_study_with_both_layouts_says_so() {
    let folder = "/repo/tests/fixtures/reads/fastq";
    let mut samples: Vec<ReadsSample> =
        ["control1", "control2", "control3", "treated1", "treated2"]
            .iter()
            .map(|name| paired(name, folder, 210_000))
            .collect();
    samples.push(single("treated3", folder, 105_000));
    assert_eq!(
        summary(&samples, folder),
        "6 samples, single-end and paired-end, 1.2 MB, in /repo/tests/fixtures/reads/fastq"
    );
    assert_eq!(
        pairs_check(&samples),
        "Some samples have a read 1 and a read 2, and some one file: single-end reads."
    );
    let selection = ReadsSelection {
        organism: ReadsOrganism::Human,
        reference: None,
        samples: samples.clone(),
        sample_sheet: None,
    };
    assert_eq!(common_folder(&selection).as_deref(), Some(folder));
    samples.retain(|s| s.name != "treated3");
    assert_eq!(
        pairs_check(&samples),
        "Every sample has a read 1 and a read 2."
    );
    let singles = vec![single("WT_1", "/x", 1_600_000_000)];
    assert_eq!(
        pairs_check(&singles),
        "Every sample has one file: single-end reads."
    );
    assert_eq!(
        sheet_summary(&samples, "/x/samples.csv"),
        "5 samples, paired-end, 1.1 MB, from samples.csv"
    );
}

#[test]
fn the_sample_sheet_lines() {
    assert_eq!(
        sheet_names_all(12),
        "The sample sheet names all 12 samples."
    );
    assert_eq!(
        sheet_guesses("samples.xlsx", 6),
        "samples.xlsx names some samples a little differently. Confirm the 6 guesses below."
    );
    assert_eq!(
        confirm_guesses_footer(6),
        "Confirm the sample sheet’s 6 guesses to continue."
    );
    assert_eq!(
        sheet_card(12, 0, 12, &["genotype".into()]),
        "Matched all 12 samples by name. Its genotype column goes to Your samples."
    );
    assert_eq!(
        sheet_card(6, 6, 12, &["genotype".into()]),
        "Matched 6 of 12 by name; 6 are guesses."
    );
    assert_eq!(
        sheet_card(11, 1, 12, &[]),
        "Matched 11 of 12 by name; 1 is a guess."
    );
}

#[test]
fn estimates_are_said_in_words() {
    assert_eq!(about(40), "about a minute");
    assert_eq!(about(186), "about 3 minutes");
    assert_eq!(about(20 * 60), "about 20 minutes");
    assert_eq!(about(70 * 60), "about an hour");
    assert_eq!(about(3 * 3600 + 120), "about 3 hours");
}

#[test]
fn memory_reads_as_the_device_shows_it() {
    assert_eq!(memory(16 * GIB), "16 GB");
    assert_eq!(memory(36 * GIB), "36 GB");
    assert_eq!(memory(64 * GIB), "64 GB");
    assert_eq!(memory(8 * GIB), "8 GB");
    assert_eq!(threshold(16_000_000_000), "16 GB");
    assert_eq!(threshold(32_000_000_000), "32 GB");
}

#[test]
fn what_will_happen_on_this_mac_and_on_a_server() {
    let p = plan(64 * GIB, 20, ReadsIndex::Full);
    let lines = will_happen(&mac(), &p, 6);
    assert_eq!(
        lines[0].1,
        "On this Mac, with 16 of its 20 cores. Keep it plugged in: on battery, closing the lid pauses counting until the Mac wakes."
    );
    assert_eq!(
        lines[1].1,
        "First, once on this Mac: the tools (sandhill-rnaseq) and the human reference (GENCODE 50), asked before anything installs or downloads."
    );
    assert_eq!(
        lines[2].1,
        "Then each sample in turn: about 3 hours for the 6, the index included."
    );
    let mut ready = plan(128 * GIB, 32, ReadsIndex::Full);
    ready.tools.state = ReadsToolsState::Ready;
    ready.reference.ready = true;
    ready.estimated_seconds = Some(2 * 3600);
    let lines = will_happen(&server(), &ready, 12);
    assert_eq!(
        lines[0].1,
        "On lab-server, at low priority, with 16 of its 32 cores. You can close Sandhill or this Mac: counting goes on."
    );
    // Nothing to set up: no "First, once" line.
    assert_eq!(lines.len(), 2);
    assert_eq!(
        lines[1].1,
        "Then each sample in turn: about 2 hours for the 12."
    );
}

#[test]
fn the_review_reads_as_drawn_with_real_numbers() {
    let p = plan(64 * GIB, 20, ReadsIndex::Full);
    assert_eq!(
        review_head(&mac(), &p, 6),
        "Count 6 samples on this Mac, after setting up what counting needs."
    );
    let checks = device_checks(&mac(), &p);
    assert_eq!(
        checks[0],
        Check {
            ok: true,
            text: "Apple silicon, 20 cores: uses 16.".into()
        }
    );
    assert_eq!(
        checks[1].text,
        "64 GB of memory: building the full index needs about 32 GB."
    );
    assert_eq!(
        checks[2].text,
        "412 GB free on /Users/someone/Documents/pilot: counting needs about 27.0 GB, the reference included."
    );
    assert_eq!(
        tools_line(&p),
        "sandhill-rnaseq, made by Sandhill’s micromamba in ~/.sandhill/environment; about 2.1 GB once installed:"
    );
    assert_eq!(
        tximport_line(&p).as_deref(),
        Some(
            "tximport 1.38.2, in sandhill-rnaseq’s own R; your R and its packages stay as they are."
        )
    );
    assert_eq!(
        reference_lines(&p, None),
        [
            "Human, GENCODE 50 (GRCh38.p14): the genome, the transcripts and the annotation, 1.2 GB from GENCODE (ftp.ebi.ac.uk), checked against GENCODE’s checksums.",
            "The full index (the whole genome as decoy): about 22.0 GB, built once in about 3 minutes."
        ]
    );
    assert_eq!(
        in_all(&p),
        "About 1.6 GB to download · 412 GB free · about 3 hours, the index included"
    );
    assert_eq!(
        mac_line(&p).as_deref(),
        Some("This will take about 3 hours on this Mac. Keep it plugged in.")
    );
    assert_eq!(small_index_line(&mac(), &p), None);
    assert!(refusals(&mac(), &p, true).is_empty());
}

#[test]
fn everything_ready_says_so() {
    let mut p = plan(128 * GIB, 32, ReadsIndex::Full);
    p.tools.state = ReadsToolsState::Ready;
    p.reference.ready = true;
    p.download_bytes = 0;
    p.estimated_seconds = Some(3 * 3600);
    p.space[0].path = "/data".into();
    p.space[0].free_bytes = 2_100_000_000_000;
    p.space[0].needed_bytes = 7_000_000_000;
    assert!(all_ready(&p));
    assert_eq!(
        review_head(&server(), &p, 12),
        "Count 12 samples on lab-server."
    );
    let checks = device_checks(&server(), &p);
    assert_eq!(
        checks[0].text,
        "Intel/AMD Linux, 32 cores: uses 16, at low priority."
    );
    assert_eq!(
        checks[1].text,
        "128 GB of memory: building the full index needs about 32 GB."
    );
    assert_eq!(
        checks[2].text,
        "2.1 TB free on /data: counting needs about 7.0 GB."
    );
    assert_eq!(
        tools_line(&p),
        "sandhill-rnaseq: ready (Salmon 2.12.0, fastp 1.4.0, MultiQC 1.35)."
    );
    assert_eq!(
        tximport_line(&p).as_deref(),
        Some("tximport 1.38.2, in sandhill-rnaseq’s own R: ready.")
    );
    assert_eq!(
        reference_lines(&p, Some("2026-12-03")),
        [
            "Human reference GENCODE 50: ready, built 2026-12-03 (full index), in /Users/someone/.sandhill/references."
        ]
    );
    assert_eq!(
        in_all(&p),
        "Nothing to download · 2.1 TB free · about 3 hours"
    );
}

#[test]
fn a_16_gb_mac_uses_the_smaller_index() {
    let p = plan(16 * GIB, 12, ReadsIndex::Small);
    let checks = device_checks(&mac(), &p);
    assert_eq!(checks[0].text, "Apple silicon, 12 cores: uses 10.");
    assert_eq!(
        checks[1].text,
        "16 GB of memory: enough for the smaller index."
    );
    assert_eq!(
        small_index_line(&mac(), &p).as_deref(),
        Some(SMALL_INDEX_MAC)
    );
    assert_eq!(
        reference_lines(&p, None)[1],
        "The smaller index (transcripts only): about 4.7 GB, built once in about a minute."
    );
}

#[test]
fn an_8_gb_mac_and_a_full_disk_are_refused_with_the_numbers() {
    let mut p = plan(8 * GIB, 8, ReadsIndex::Small);
    p.review = None;
    p.problems = vec![
        "This device has 8.6 GB of memory. The small index needs at least 16.0 GB of memory."
            .into(),
    ];
    let checks = device_checks(&mac(), &p);
    assert_eq!(
        checks[1],
        Check {
            ok: false,
            text: "8 GB of memory.".into()
        }
    );
    let refused = refusals(&mac(), &p, true);
    assert_eq!(
        refused,
        [Refusal {
            text: "This Mac has 8 GB of memory; counting human reads needs 16 GB.".into(),
            way: Way::Server
        }]
    );

    let mut p = plan(36 * GIB, 12, ReadsIndex::Full);
    p.review = None;
    p.space[0].free_bytes = 38_000_000_000;
    p.space[0].enough = false;
    p.problems = vec![
        "The disk at /Users/someone/Documents/pilot has 38.0 GB free. This needs 27.0 GB and leaves 20.0 GB free.".into(),
    ];
    assert!(!device_checks(&mac(), &p)[2].ok);
    assert_eq!(
        refusals(&mac(), &p, true),
        [Refusal {
            text: "This Mac has 38.0 GB free; counting needs about 27.0 GB, and Sandhill keeps 20.0 GB free.".into(),
            way: Way::Space
        }]
    );
}

#[test]
fn a_reference_that_does_not_fit_the_home_folder_offers_change() {
    let mut p = plan(128 * GIB, 32, ReadsIndex::Full);
    p.review = None;
    p.space = vec![
        ReadsSpace {
            path: "/data/projects".into(),
            purposes: vec!["Analysis and trimmed reads".into()],
            free_bytes: 2_100_000_000_000,
            reserve_bytes: 20_000_000_000,
            needed_bytes: 7_000_000_000,
            enough: true,
        },
        ReadsSpace {
            path: "/home/someone/.sandhill".into(),
            purposes: vec!["Read-counting tools".into(), "GENCODE reference".into()],
            free_bytes: 4_200_000_000,
            reserve_bytes: 1_000_000_000,
            needed_bytes: 25_000_000_000,
            enough: false,
        },
    ];
    let checks = device_checks(&server(), &p);
    assert_eq!(
        checks[2].text,
        "2.1 TB free on /data/projects, where the analysis is: counting needs about 7.0 GB."
    );
    assert_eq!(
        checks[3],
        Check {
            ok: false,
            text: "4.2 GB free on /home/someone/.sandhill: the reference needs about 25.0 GB."
                .into()
        }
    );
    assert_eq!(
        refusals(&server(), &p, true),
        [Refusal {
            text: "The reference doesn’t fit in lab-server’s home folder. Change… picks a disk with more room, and lab-server remembers it.".into(),
            way: Way::Folder
        }]
    );
}

#[test]
fn other_problems_are_the_background_programs_words() {
    let mut p = plan(64 * GIB, 2, ReadsIndex::Full);
    p.review = None;
    p.problems = vec!["This device has 2 cores. Counting reads needs at least 4.".into()];
    assert_eq!(
        refusals(&mac(), &p, true),
        [Refusal {
            text: "This device has 2 cores. Counting reads needs at least 4.".into(),
            way: Way::Server
        }]
    );
}

fn progress(name: &str, stage: ReadsSampleStage) -> ReadsSampleProgress {
    let done = stage == ReadsSampleStage::Done;
    ReadsSampleProgress {
        cells: None,
        name: name.into(),
        stage,
        reads: done.then_some(31_200_000),
        percent_counted: done.then_some(93.2),
        library_type: done.then(|| "ISR".into()),
        message: None,
    }
}

fn counting() -> ReadsRunState {
    let mut samples: Vec<ReadsSampleProgress> = run42()
        .iter()
        .map(|s| progress(&s.name, ReadsSampleStage::Waiting))
        .collect();
    for s in &mut samples[..4] {
        *s = progress(&s.name.clone(), ReadsSampleStage::Done);
    }
    samples[4].stage = ReadsSampleStage::Counting;
    ReadsRunState {
        stage: ReadsStage::CountingSamples,
        terminal: Some("job-1".into()),
        started_at: Some(1),
        elapsed_seconds: 72 * 60,
        estimated_remaining_seconds: Some(100 * 60),
        completed_samples: 4,
        samples,
        ..Default::default()
    }
}

#[test]
fn counting_reads_in_the_settled_time_format() {
    let state = counting();
    assert_eq!(
        top_line(&state, &server(), ReadsOrganism::Human),
        "Sample 5 of 12 · counting · 1h 12m so far · about 1h 40m left"
    );
    assert_eq!(
        rail_line(&state).as_deref(),
        Some("Sample 5 of 12 · counting")
    );
    assert_eq!(
        footer_running(&state, ReadsOrganism::Human),
        "Counting the reads · 1h 12m so far"
    );
    let (title, line) = stop_question(&state);
    assert_eq!(title, "Stop counting?");
    assert_eq!(
        line,
        "The 4 finished samples are kept; WT_5 is thrown away."
    );
    // The time left only once a sample is done.
    let mut first = state.clone();
    first.estimated_remaining_seconds = None;
    first.elapsed_seconds = 31 * 60 + 4;
    assert_eq!(
        top_line(&first, &mac(), ReadsOrganism::Human),
        "Sample 5 of 12 · counting · 31m 04s so far"
    );
}

#[test]
fn setting_up_downloading_and_building() {
    let mut state = counting();
    state.stage = ReadsStage::InstallingTools;
    assert_eq!(
        top_line(&state, &server(), ReadsOrganism::Human),
        "Setting up: making sandhill-rnaseq"
    );
    assert_eq!(rail_line(&state).as_deref(), Some("Setting up"));
    state.stage = ReadsStage::DownloadingReference;
    state.transfer = Some(ReadsTransfer {
        file: "GRCh38.primary_assembly.genome.fa.gz".into(),
        bytes: 640_000_000,
        total_bytes: 1_157_912_228,
    });
    assert_eq!(
        top_line(&state, &server(), ReadsOrganism::Human),
        "Downloading the human reference: 640 MB of 1.2 GB"
    );
    assert_eq!(
        rail_line(&state).as_deref(),
        Some("Downloading the reference")
    );
    state.stage = ReadsStage::BuildingIndex;
    state.elapsed_seconds = 24 * 60 + 10;
    assert_eq!(
        top_line(&state, &server(), ReadsOrganism::Human),
        "Building the index (once on this server) · 24m 10s so far"
    );
    assert_eq!(
        top_line(&state, &mac(), ReadsOrganism::Human),
        "Building the index (once on this Mac) · 24m 10s so far"
    );
    assert_eq!(rail_line(&state).as_deref(), Some("Building the index"));
}

#[test]
fn stopped_and_continued() {
    let mut state = counting();
    state.stage = ReadsStage::Stopped;
    state.samples[4].stage = ReadsSampleStage::Waiting;
    state.message = Some("Finished samples are kept.".into());
    assert_eq!(stopped_line(&state), "Stopped. 4 of 12 samples are done.");
    assert_eq!(rail_line(&state).as_deref(), Some("Stopped: 4 of 12 done"));
    assert_eq!(
        stopped_footer(&state),
        "Counting stopped: 4 of 12 samples are done."
    );
    assert_eq!(
        stopped_detail(&state, true, Some("WT_5")).as_deref(),
        Some(
            "You stopped counting. The 4 finished samples are kept; WT_5 is counted again when you continue."
        )
    );
    // Stopped some other way: the background program's reason.
    assert_eq!(
        stopped_detail(&state, false, None).as_deref(),
        Some("Finished samples are kept.")
    );
    assert_eq!(
        continued_line(4).as_deref(),
        Some("Continued: the 4 samples counted before were skipped.")
    );
    assert_eq!(continued_line(0), None);
}

#[test]
fn done_reads_as_drawn() {
    let mut state = counting();
    state.stage = ReadsStage::Done;
    state.elapsed_seconds = 2 * 3600 + 41 * 60;
    state.estimated_remaining_seconds = None;
    state.completed_samples = 12;
    let reads = [
        31.2, 29.8, 33.5, 30.1, 28.4, 32.0, 34.2, 28.1, 30.4, 31.7, 29.3, 32.6,
    ];
    let shares = [
        93.0, 92.0, 94.0, 93.0, 92.0, 93.0, 94.0, 91.0, 85.0, 93.0, 92.0, 93.0,
    ];
    for (ix, s) in state.samples.iter_mut().enumerate() {
        *s = progress(&s.name.clone(), ReadsSampleStage::Done);
        s.reads = Some((reads[ix] * 1e6) as u64);
        s.percent_counted = Some(shares[ix]);
    }
    state.counts = Some("results/reads/gene_counts.tsv".into());
    assert_eq!(
        done_sentence(&state),
        "Counted 12 of 12 samples in 2h 41m: 28.1 to 34.2 million read pairs each, 85% to 94% of them counted."
    );
    assert_eq!(rail_line(&state), None);
    assert_eq!(
        library_line(&state.samples),
        Some((
            true,
            "Library type: paired-end, stranded (reverse), the same in every sample.".into()
        ))
    );
    // One sample failed: the others are counted.
    state.samples[7].stage = ReadsSampleStage::Failed;
    state.completed_samples = 11;
    state.stage = ReadsStage::Failed;
    state.elapsed_seconds = 2 * 3600 + 37 * 60;
    assert_eq!(
        done_sentence(&state),
        "Counted 11 of 12 samples in 2h 37m. KO_2 failed."
    );
    assert_eq!(
        partial_footer(&state),
        "11 of 12 samples counted: KO_2 failed."
    );
}

#[test]
fn the_fixture_counts_read_as_numbers_not_millions() {
    let mut state = ReadsRunState {
        stage: ReadsStage::Done,
        elapsed_seconds: 5 * 60 + 12,
        completed_samples: 2,
        samples: vec![
            progress("control1", ReadsSampleStage::Done),
            progress("treated3", ReadsSampleStage::Done),
        ],
        ..Default::default()
    };
    state.samples[0].reads = Some(3_987);
    state.samples[0].percent_counted = Some(97.4);
    state.samples[1].reads = Some(1_994);
    state.samples[1].percent_counted = Some(96.6);
    state.samples[1].library_type = Some("SR".into());
    assert_eq!(
        done_sentence(&state),
        "Counted 2 of 2 samples in 5m 12s: 1,994 to 3,987 reads each, 97% of them counted."
    );
    // An experiment's analysis made from a run: where, not how long.
    let mut made = state.clone();
    made.elapsed_seconds = 0;
    made.counted_in = Some("Run 2026-12-17".into());
    assert_eq!(
        done_sentence(&made),
        "Counted in Run 2026-12-17: 1,994 to 3,987 reads each, 97% of them counted."
    );
    // Made from the full pipeline's counts: the share is STAR's.
    made.counts = Some(sandhill_proto::PIPELINE_COUNTS.into());
    assert_eq!(
        done_sentence(&made),
        "Counted in Run 2026-12-17: 1,994 to 3,987 reads each, 97% of them aligned to one place."
    );
    assert_eq!(reads_cell(1_994), "1,994");
    assert_eq!(reads_cell(31_200_000), "31.2 M");
    assert_eq!(
        library_line(&state.samples),
        Some((
            false,
            "Library types differ between samples: paired-end, stranded (reverse); single-end, stranded (reverse).".into()
        ))
    );
}

#[test]
fn library_types_in_plain_words() {
    assert_eq!(library_words("ISR"), "paired-end, stranded (reverse)");
    assert_eq!(library_words("ISF"), "paired-end, stranded (forward)");
    assert_eq!(library_words("IU"), "paired-end, unstranded");
    assert_eq!(library_words("SR"), "single-end, stranded (reverse)");
    assert_eq!(library_words("SF"), "single-end, stranded (forward)");
    assert_eq!(library_words("U"), "single-end, unstranded");
}

#[test]
fn the_reference_line_while_counting() {
    let p = plan(64 * GIB, 20, ReadsIndex::Full);
    assert_eq!(
        reference_ready(&p.reference.reference, Some("2026-11-27"), "2026-11-27"),
        "Human reference GENCODE 50: ready, built today (full index)."
    );
    assert_eq!(
        reference_ready(&p.reference.reference, Some("2026-11-20"), "2026-11-27"),
        "Human reference GENCODE 50: ready, built 2026-11-20 (full index)."
    );
    assert_eq!(
        parent_folder(&p.reference.reference.folder),
        "/Users/someone/.sandhill/references"
    );
}
