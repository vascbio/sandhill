//! The full pipeline's words against the approved wording, with the
//! drawings' study (12 paired-end samples on lab-server) and the background
//! program's real pins (nf-core/rnaseq 3.28.0, its 7.36 GB of images,
//! sandhill-nextflow's 603.7 MB).

use sandhill_proto::{
    GuidedLeftOut, PipelineAction, PipelineContainer, PipelineContainerKind, PipelineContainers,
    PipelineFailure, PipelineFailureKind, PipelineFile, PipelineOptions, PipelinePlan,
    PipelineProblem, PipelineProblemKind, PipelineReference, PipelineRelease, PipelineRunState,
    PipelineSampleProgress, PipelineSampleStage, PipelineSetupLine, PipelineSetupStep,
    PipelineStage, PipelineStarIndex, PipelineStarIndexState, PipelineStepState, PipelineStudyRow,
    PipelineStudyStep, PlannedPackage, ReadsIndex, ReadsOrganism, ReadsReferenceFile,
    ReadsReferenceOrigin, ReadsReferenceRole, ReadsReferenceUsed, ReadsSpace, ReadsToolsPlan,
    ReadsToolsState,
};

use super::*;

const GIB: u64 = 1 << 30;

pub(crate) fn lab() -> Device<'static> {
    Device {
        label: "lab-server",
        mac: false,
    }
}

fn package(name: &str, version: &str, source: &str) -> PlannedPackage {
    PlannedPackage {
        name: name.into(),
        spec: format!("{}={version}", name.to_ascii_lowercase()),
        source: source.into(),
        version: Some(version.into()),
    }
}

pub(crate) fn apptainer() -> PipelineContainer {
    PipelineContainer {
        kind: PipelineContainerKind::Apptainer,
        version: Some("1.4.5".into()),
        path: "/usr/bin/apptainer".into(),
        usable: true,
        note: None,
    }
}

fn disk(path: &str, purposes: &[&str], free: u64, needed: u64) -> ReadsSpace {
    ReadsSpace {
        path: path.into(),
        purposes: purposes.iter().map(|p| p.to_string()).collect(),
        free_bytes: free,
        reserve_bytes: 20_000_000_000,
        needed_bytes: needed,
        enough: free >= needed + 20_000_000_000,
    }
}

pub(crate) fn human() -> ReadsReferenceUsed {
    ReadsReferenceUsed {
        organism: ReadsOrganism::Human,
        release: "50".into(),
        genome: "GRCh38.p14".into(),
        index: ReadsIndex::Full,
        folder: "/scratch/sandhill-references/human-50/full-salmon-2.12.0".into(),
        salmon_version: "2.12.0".into(),
        origin: ReadsReferenceOrigin::Gencode,
    }
}

fn reference_file(
    name: &str,
    role: ReadsReferenceRole,
    bytes: u64,
    ready: bool,
) -> ReadsReferenceFile {
    ReadsReferenceFile {
        name: name.into(),
        url: format!("https://ftp.ebi.ac.uk/{name}"),
        md5: String::new(),
        bytes,
        ready,
        sha256: None,
        role: Some(role),
        input: None,
    }
}

/// The first full run on lab-server: Apptainer found; Nextflow, the
/// pipeline, its images and the STAR index all new; the reference ready.
pub(crate) fn server_plan() -> PipelinePlan {
    PipelinePlan {
        review: Some("review-1".into()),
        options: PipelineOptions::default(),
        device_cores: 32,
        memory_bytes: Some(128 * GIB),
        minimum_cores: 16,
        minimum_memory_bytes: 64_000_000_000,
        typical_free_bytes: 500_000_000_000,
        cores_to_use: 16,
        memory_to_use_bytes: 128 * GIB - 8_000_000_000,
        scheduler: None,
        containers: PipelineContainers {
            chosen: Some(apptainer()),
            found: vec![apptainer()],
            problem: None,
        },
        tools: ReadsToolsPlan {
            name: "sandhill-nextflow".into(),
            folder: "/home/someone/.sandhill/environment/nextflow-tools".into(),
            tool: "Micromamba".into(),
            state: ReadsToolsState::NotInstalled,
            packages: vec![
                package("Nextflow", "26.10.7", "bioconda"),
                package("Java", "21.0.13.1", "conda-forge"),
            ],
            download_bytes: 288_800_000,
            installed_bytes: 603_700_000,
            steps: Vec::new(),
        },
        pipeline: PipelineRelease {
            name: "nf-core/rnaseq".into(),
            release: "3.28.0".into(),
            commit: "f24c6c0e9469d04975d87c3a8bf9020800978782".into(),
            nextflow_minimum: "25.10.4".into(),
            plugins: vec!["nf-schema@2.7.3".into(), "nf-core-utils@0.7.0".into()],
            star_version: "2.7.11b".into(),
            salmon_version: "2.11.0".into(),
            settings: "nf-core's default settings".into(),
            images: Vec::new(),
            image_bytes: 7_360_000_000,
            image_download_bytes: 7_360_000_000,
            images_folder: Some("/scratch/sandhill-references/images".into()),
            fetched: false,
            scratch_bytes: 0,
        },
        reference: PipelineReference {
            reference: human(),
            folder: "/scratch/sandhill-references/human-50".into(),
            files: vec![
                reference_file(
                    "GRCh38.primary_assembly.genome.fa.gz",
                    ReadsReferenceRole::Genome,
                    845_600_000,
                    true,
                ),
                reference_file(
                    "gencode.v50.chr_patch_hapl_scaff.annotation.gtf.gz",
                    ReadsReferenceRole::Annotation,
                    60_000_000,
                    true,
                ),
            ],
            download_bytes: 0,
            copy_bytes: 0,
            gencode: true,
            star_index: PipelineStarIndex {
                state: PipelineStarIndexState::BuiltByThisRun,
                folder: "/scratch/sandhill-references/human-50/star-2.7.11b-rnaseq-3.28.0".into(),
                star_version: "2.7.11b".into(),
                bytes: None,
                built_on: None,
                build_bytes: 32_000_000_000,
                build_seconds: 3600,
                builder: None,
            },
        },
        work_folder: "/data/projects/KO vs WT/pipeline/work".into(),
        space: vec![
            disk("/data", &[RESULTS, WORK], 2_100_000_000_000, 480_000_000_000),
            disk("/scratch", &[REFERENCE, IMAGES], 1_600_000_000_000, 39_400_000_000),
            disk("/home", &[NEXTFLOW], 212_000_000_000, 1_000_000_000),
        ],
        download_bytes: 288_800_000 + 7_360_000_000,
        estimated_seconds: Some(14 * 3600),
        problems: Vec::new(),
        files: vec![
            PipelineFile {
                path: "pipeline/samplesheet.csv".into(),
                text: "sample,fastq_1,fastq_2,strandedness\nWT_1,/data/run42/WT_1_S1_R1_001.fastq.gz,/data/run42/WT_1_S1_R2_001.fastq.gz,auto\nWT_2,/data/run42/WT_2_S2_R1_001.fastq.gz,/data/run42/WT_2_S2_R2_001.fastq.gz,auto\nWT_3,a,b,auto\nWT_4,a,b,auto\n".into(),
            },
            PipelineFile {
                path: "pipeline/params.yaml".into(),
                text: "input: samplesheet.csv\noutdir: results/pipeline\n".into(),
            },
            PipelineFile {
                path: "pipeline/sandhill.config".into(),
                text: "process.resourceLimits = [cpus: 16, memory: 120.GB]\n".into(),
            },
            PipelineFile {
                path: "pipeline/run-pipeline.sh".into(),
                text: "#!/usr/bin/env bash\nnice nextflow run nf-core/rnaseq\n".into(),
            },
        ],
        atac: None,
    }
}

/// The next analysis on lab-server: everything there, the index kept.
pub(crate) fn ready_plan() -> PipelinePlan {
    let mut p = server_plan();
    p.tools.state = ReadsToolsState::Ready;
    p.pipeline.fetched = true;
    p.pipeline.image_download_bytes = 0;
    p.reference.star_index.state = PipelineStarIndexState::Kept;
    p.reference.star_index.bytes = Some(29_800_000_000);
    p.reference.star_index.built_on = Some("2026-12-14".into());
    p.download_bytes = 0;
    p.estimated_seconds = Some(13 * 3600);
    p.space = vec![disk(
        "/data",
        &[RESULTS, WORK],
        2_100_000_000_000,
        450_000_000_000,
    )];
    p
}

pub(crate) const NAMES: [&str; 12] = [
    "WT_1", "WT_2", "WT_3", "WT_4", "WT_5", "WT_6", "KO_1", "KO_2", "KO_3", "KO_4", "KO_5", "KO_6",
];

const READS: [f64; 12] = [
    31.2, 29.8, 33.5, 30.1, 28.4, 32.0, 34.2, 28.1, 30.4, 31.7, 29.3, 32.6,
];
const ALIGNED: [f64; 12] = [
    92.0, 91.0, 93.0, 92.0, 90.0, 92.0, 93.0, 90.0, 84.0, 92.0, 91.0, 92.0,
];

pub(crate) fn sample(ix: usize, stage: PipelineSampleStage) -> PipelineSampleProgress {
    let done = stage == PipelineSampleStage::Done;
    PipelineSampleProgress {
        name: NAMES[ix].into(),
        stage,
        retrying: false,
        paired: true,
        reads: done.then(|| (READS[ix] * 1e6) as u64),
        percent_aligned: done.then_some(ALIGNED[ix]),
        reused_steps: 0,
        message: None,
        atac: None,
    }
}

fn study(states: [PipelineStepState; 3]) -> Vec<PipelineStudyRow> {
    [
        PipelineStudyStep::AddingUpCounts,
        PipelineStudyStep::ComparingSamples,
        PipelineStudyStep::MakingReport,
    ]
    .into_iter()
    .zip(states)
    .map(|(step, state)| PipelineStudyRow { step, state })
    .collect()
}

fn setup(step: PipelineSetupStep, state: PipelineStepState) -> PipelineSetupLine {
    PipelineSetupLine {
        step,
        state,
        bytes: None,
        total_bytes: None,
    }
}

/// The drawings' running state: 4 done, 3 aligning, KO_2 tried again with
/// more memory, 5h 20m so far.
pub(crate) fn running_state() -> PipelineRunState {
    use PipelineSampleStage as S;
    let stages = [
        S::Done,
        S::Done,
        S::Done,
        S::Done,
        S::MeasuringQuality,
        S::Counting,
        S::Aligning,
        S::Aligning,
        S::Aligning,
        S::Aligning,
        S::Trimming,
        S::Checking,
    ];
    let mut samples: Vec<_> = stages
        .iter()
        .enumerate()
        .map(|(ix, st)| sample(ix, *st))
        .collect();
    samples[7].retrying = true;
    let done = PipelineStepState::Done;
    PipelineRunState {
        stage: PipelineStage::Running,
        terminal: Some("job-7".into()),
        started_at: Some(1),
        elapsed_seconds: 5 * 3600 + 20 * 60,
        estimated_remaining_seconds: Some(9 * 3600 + 10 * 60),
        completed_samples: 4,
        samples,
        study: study([PipelineStepState::Waiting; 3]),
        setup: vec![
            setup(PipelineSetupStep::InstallingNextflow, done),
            setup(PipelineSetupStep::FetchingPipeline, done),
            PipelineSetupLine {
                step: PipelineSetupStep::GettingImages,
                state: done,
                bytes: Some(7_360_000_000),
                total_bytes: Some(7_360_000_000),
            },
            setup(PipelineSetupStep::PreparingReference, done),
            setup(PipelineSetupStep::BuildingStarIndex, done),
            setup(PipelineSetupStep::KeepingStarIndex, done),
        ],
        ..Default::default()
    }
}

/// The images arriving while the first samples are checked and trimmed.
pub(crate) fn images_state() -> PipelineRunState {
    use PipelineSampleStage as S;
    let mut state = running_state();
    for (ix, s) in state.samples.iter_mut().enumerate() {
        *s = sample(
            ix,
            match ix {
                0..=3 => S::Trimming,
                4 | 5 => S::Checking,
                _ => S::Waiting,
            },
        );
    }
    state.completed_samples = 0;
    state.elapsed_seconds = 38 * 60 + 20;
    state.estimated_remaining_seconds = None;
    state.setup[2] = PipelineSetupLine {
        step: PipelineSetupStep::GettingImages,
        state: PipelineStepState::Running,
        bytes: Some(3_100_000_000),
        total_bytes: Some(7_360_000_000),
    };
    state.setup[4].state = PipelineStepState::Running;
    state.setup[5].state = PipelineStepState::Waiting;
    state
}

/// Every sample done; the study adding up the counts.
pub(crate) fn last_state() -> PipelineRunState {
    let mut state = running_state();
    for (ix, s) in state.samples.iter_mut().enumerate() {
        *s = sample(ix, PipelineSampleStage::Done);
    }
    state.completed_samples = 12;
    state.elapsed_seconds = 15 * 3600 + 50 * 60;
    state.estimated_remaining_seconds = None;
    state.study = study([
        PipelineStepState::Running,
        PipelineStepState::Waiting,
        PipelineStepState::Waiting,
    ]);
    state
}

/// The run done and handed over, 16h 42m.
pub(crate) fn done_state() -> PipelineRunState {
    let mut state = last_state();
    state.stage = PipelineStage::Done;
    state.elapsed_seconds = 16 * 3600 + 42 * 60;
    state.study = study([PipelineStepState::Done; 3]);
    state.counts = Some(sandhill_proto::PIPELINE_COUNTS.into());
    state.counts_in_use = true;
    state.multiqc_report = Some(sandhill_proto::PIPELINE_MULTIQC.into());
    state.star_index =
        Some("/scratch/sandhill-references/human-50/star-2.7.11b-rnaseq-3.28.0".into());
    state.work_folder = Some(sandhill_proto::PipelineWorkFolder {
        path: "/data/projects/KO vs WT/pipeline/work".into(),
        bytes: Some(412_000_000_000),
        inside_analysis: true,
        deleting: false,
    });
    state.alignments = Some(sandhill_proto::PipelineAlignments {
        folder: "results/pipeline/star_salmon".into(),
        files: Vec::new(),
        bytes: 52_000_000_000,
    });
    state
}

/// Stopped by the person with 4 samples done.
pub(crate) fn stopped_state() -> PipelineRunState {
    let mut state = running_state();
    state.stage = PipelineStage::Stopped;
    state.estimated_remaining_seconds = None;
    state.can_continue = true;
    state.work_folder = Some(sandhill_proto::PipelineWorkFolder {
        path: "/data/projects/KO vs WT/pipeline/work".into(),
        bytes: Some(186_000_000_000),
        inside_analysis: true,
        deleting: false,
    });
    state
}

pub(crate) fn failure(
    kind: PipelineFailureKind,
    sample: Option<&str>,
    tool: Option<&str>,
    message: &str,
    advice: &str,
    actions: &[PipelineAction],
) -> PipelineFailure {
    PipelineFailure {
        kind,
        sample: sample.map(str::to_owned),
        step: None,
        tool: tool.map(str::to_owned),
        message: message.into(),
        advice: advice.into(),
        actions: actions.to_vec(),
        step_log: None,
        file: None,
        reason: None,
        image: None,
    }
}

pub(crate) fn reference_download_failure() -> PipelineFailure {
    let mut failure = failure(
        PipelineFailureKind::Reference,
        None,
        None,
        "Sandhill couldn't connect to ftp.ebi.ac.uk after 3 tries while downloading gencode.v50.chr_patch_hapl_scaff.annotation.gtf.gz. The connection was refused. The problem could be with the site or the server's network.",
        "Download on This Mac and Send brings the missing files from this Mac (974 MB). Or ask whoever runs the server to allow connections to ftp.ebi.ac.uk, or put the files (gencode.v50.chr_patch_hapl_scaff.annotation.gtf.gz, GRCh38.primary_assembly.genome.fa.gz) in /scratch/refs/human-50/sources yourself: Sandhill reuses files whose sizes and checksums match. Then select Continue Counting.",
        &[
            PipelineAction::DownloadAndSend,
            PipelineAction::ChangeReferenceFolder,
            PipelineAction::Continue,
        ],
    );
    failure.file = Some("gencode.v50.chr_patch_hapl_scaff.annotation.gtf.gz".into());
    failure
}

#[test]
fn a_reference_download_failure_keeps_the_hosts_files_and_counting_advice() {
    let failure = reference_download_failure();
    let shown = super::failure(&failure, &stopped_state(), &lab(), None);
    assert_eq!(shown.message, Some(curly(&failure.message)));
    assert_eq!(shown.advice, Some(failure.advice));
    assert_eq!(
        shown.footer,
        "Sandhill couldn’t connect to ftp.ebi.ac.uk after 3 tries while downloading gencode.v50.chr_patch_hapl_scaff.annotation.gtf.gz."
    );
    assert_eq!(shown.buttons, vec![Button::Send, Button::ReferenceFolder]);
    assert_eq!(
        Button::Send.label(),
        "Download on This Mac and Send",
        "the quick count's own words"
    );
    assert!(shown.resume);
}

#[test]
fn download_on_this_mac_and_send_comes_before_change_for_downloads_only() {
    // Saved before the server offered it: the failure names its file.
    let mut saved = reference_download_failure();
    saved.actions = vec![
        PipelineAction::ChangeReferenceFolder,
        PipelineAction::Continue,
    ];
    let shown = super::failure(&saved, &stopped_state(), &lab(), None);
    assert_eq!(shown.buttons, vec![Button::Send, Button::ReferenceFolder]);
    // A folder problem: sending would fail the same way.
    let folder = failure(
        PipelineFailureKind::Reference,
        None,
        None,
        "The reference couldn't be prepared in /scratch/refs/human-50. No space left on device (os error 28)",
        "Check that the folder is there, that you can write to it and that it has room, then select Continue Counting.",
        &[
            PipelineAction::ChangeReferenceFolder,
            PipelineAction::Continue,
        ],
    );
    let shown = super::failure(&folder, &stopped_state(), &lab(), None);
    assert_eq!(shown.buttons, vec![Button::ReferenceFolder]);
}

#[test]
fn the_way_lines_and_the_first_page_read_as_drawn() {
    assert_eq!(
        WAY_QUICK,
        "Counted the quick way, with Salmon. Need alignments for a genome browser?"
    );
    assert_eq!(USE_PIPELINE, "Use the Full Pipeline…");
    assert_eq!(
        WAY_PIPELINE,
        "Counted with the full pipeline, which keeps the alignments. Only need the counts?"
    );
    assert_eq!(USE_QUICK, "Use the Quick Count");
    assert_eq!(
        explanation("nf-core/rnaseq", "3.28.0", "human", None, false),
        "nf-core/rnaseq 3.28.0 with nf-core’s default settings: Trim Galore trims each sample’s reads, STAR aligns them to the human genome, and Salmon counts them from the alignments. It keeps the alignments and measures each library along the genome. Your FASTQ files are only read, never changed."
    );
    // ATAC-seq says what it leaves out, as ChIP-seq does (the gene-body
    // matrix: `docs/design/performance-plan.md`, phase 2).
    assert_eq!(
        explanation("nf-core/atacseq", "2.2.0dev", "human", None, false),
        "nf-core/atacseq 2.2.0dev with nf-core’s defaults and narrow peaks, without its gene-body profile figure: Trim Galore trims each sample’s reads, BWA aligns them to the human genome, and MACS3 finds each sample’s peaks. Reads on mitochondrial DNA or in problem regions, duplicates and reads placed in several places are left out first. Your FASTQ files are only read, never changed."
    );
    assert_eq!(
        peaks_word(None),
        "narrow peaks, without its gene-body profile figure"
    );
    let lines = will_happen(&lab(), &server_plan(), 12);
    assert_eq!(
        lines,
        vec![
            (
                "device.linux",
                "On lab-server, at low priority, with 16 of its 32 cores. You can close Sandhill or this Mac: the pipeline goes on.".to_string()
            ),
            (
                "doc.download",
                "First, once on lab-server: Nextflow and Java (sandhill-nextflow), the pipeline and its tools’ images, asked before anything installs or downloads.".to_string()
            ),
            (
                "history",
                "Then about 14 hours for the 12 samples, an hour of it building the STAR index, once on lab-server.".to_string()
            ),
        ]
    );
    // Everything there: no line on what comes first, no index to build.
    let ready = will_happen(&lab(), &ready_plan(), 12);
    assert_eq!(ready.len(), 2);
    assert_eq!(ready[1].1, "Then about 13 hours for the 12 samples.");
    assert_eq!(
        cores_line(&lab(), &server_plan()),
        "of 32 on lab-server; the pipeline runs at low priority."
    );
    assert_eq!(
        work_folder_note(&lab()),
        "Nextflow’s working files: about 20 to 40 GB a sample, kept until you delete them. A folder on another disk, such as a scratch disk, is remembered for lab-server."
    );
}

#[test]
fn the_review_reads_as_drawn() {
    let plan = server_plan();
    assert_eq!(
        review_head(&lab(), &plan, 12),
        "Count 12 samples with the full pipeline on lab-server, after setting up what it needs."
    );
    assert_eq!(
        review_head(&lab(), &ready_plan(), 12),
        "Count 12 samples with the full pipeline on lab-server."
    );
    let texts: Vec<String> = server_checks(&plan)
        .into_iter()
        .map(|c| {
            assert!(c.ok, "{}", c.text);
            c.text
        })
        .collect();
    assert_eq!(
        texts,
        [
            "Intel/AMD Linux, 32 cores: uses 16, at low priority.",
            "128 GB of memory: the pipeline may use 121 GB; STAR needs about 38 GB for the human genome.",
            "2.1 TB free on /data, where the analysis is: the work folder and the results need about 480 GB.",
            "1.6 TB free on /scratch, the reference folder: the STAR index and the tools’ images need about 39 GB.",
            "212 GB free on /home: Nextflow, Java and the pipeline need about 1 GB.",
        ]
    );
    let container = container_check(&plan);
    assert!(container.ok);
    assert_eq!(
        container.text,
        "Apptainer 1.4.5 runs each tool in its container, as you."
    );
    assert_eq!(
        tools_line(&plan),
        "sandhill-nextflow, made by Sandhill’s micromamba in ~/.sandhill/environment; about 604 MB once installed:"
    );
    assert_eq!(
        pipeline_lines(&plan),
        (
            (
                false,
                "nf-core/rnaseq 3.28.0, with nf-core’s default settings: from GitHub with its two plugins, kept in ~/.sandhill/nextflow.".to_string()
            ),
            Some("The tools’ images, one sealed bundle per tool, fetched by Nextflow the first time each tool runs: about 7 GB, kept in /scratch/sandhill-references/images.".to_string())
        )
    );
    assert_eq!(
        reference_lines(&lab(), &plan),
        vec![
            RefLine::Ready(
                "Human, GENCODE 50 (GRCh38.p14): the genome and the annotation are ready, in /scratch/sandhill-references.".into()
            ),
            RefLine::Plain(
                "STAR index: built by this run, then kept. About 32 GB, an hour and 38 GB of memory, once on lab-server.".into()
            ),
        ]
    );
    assert_eq!(work_folder_free(&plan), Some(2_100_000_000_000));
    assert_eq!(
        WORK_FOLDER_REVIEW,
        "Nextflow’s working files, about 20 to 40 GB a sample. They stay until you delete them, so Continue Counting can reuse finished steps."
    );
    assert_eq!(
        in_all(&plan),
        "About 7.6 GB to download · 2.1 TB free · about 14 hours, the STAR index included"
    );
    assert_eq!(
        downloads_line(&plan).as_deref(),
        Some(
            "Downloads come from GitHub, Nextflow’s plugin index, conda-forge, bioconda, the registries the pipeline names. Nothing here needs an administrator’s password."
        )
    );
    assert_eq!(
        estimates_line(&lab()),
        "Sizes and times are estimates until a run on lab-server measures them."
    );
    assert_eq!(
        FILES_LINE,
        "The files: samplesheet.csv, params.yaml, sandhill.config and run-pipeline.sh, which runs the pipeline without Sandhill too."
    );
    let (name, text, more) = file_shown(&plan.files[0].path, &plan.files[0].text);
    assert_eq!(name, "samplesheet.csv");
    assert_eq!(text.lines().count(), 3);
    assert_eq!(more.as_deref(), Some("and 2 more samples"));
    assert!(refusals(&lab(), &plan).is_empty());
}

#[test]
fn everything_ready_says_so() {
    let plan = ready_plan();
    assert!(all_ready(&plan));
    assert_eq!(
        tools_line(&plan),
        "sandhill-nextflow: ready (Nextflow 26.10.7, Java 21)."
    );
    assert_eq!(
        pipeline_lines(&plan),
        (
            (
                true,
                "nf-core/rnaseq 3.28.0, with nf-core’s default settings: ready, with its tools’ images (7.4 GB).".to_string()
            ),
            None
        )
    );
    assert_eq!(
        reference_lines(&lab(), &plan),
        vec![RefLine::Ready(
            "Human, GENCODE 50 (GRCh38.p14), with its STAR index (29.8 GB, built 2026-12-14): ready, in /scratch/sandhill-references.".into()
        )]
    );
    assert_eq!(
        in_all(&plan),
        "Nothing to download · 2.1 TB free · about 13 hours"
    );
    assert_eq!(downloads_line(&plan), None);
    assert_eq!(
        server_checks(&plan)[2].text,
        "2.1 TB free on /data: the work folder and the results need about 450 GB."
    );
}

#[test]
fn a_server_with_no_reference_yet_gets_the_genome_first() {
    let mut plan = server_plan();
    for f in &mut plan.reference.files {
        f.ready = false;
    }
    plan.reference.download_bytes = 905_600_000;
    plan.reference.folder = "/home/someone/.sandhill/references/human-50".into();
    plan.space = vec![
        disk(
            "/data",
            &[RESULTS, WORK],
            2_100_000_000_000,
            480_000_000_000,
        ),
        disk(
            "/home",
            &[REFERENCE, IMAGES, NEXTFLOW],
            212_000_000_000,
            42_000_000_000,
        ),
    ];
    plan.pipeline.images_folder = Some("~/.sandhill/references/images".into());
    assert_eq!(
        server_checks(&plan)[3].text,
        "212 GB free on /home: the reference, the STAR index, the tools’ images, Nextflow and the pipeline need about 42 GB."
    );
    let lines = reference_lines(&lab(), &plan);
    assert_eq!(
        lines[0],
        RefLine::Plain(
            "Human, GENCODE 50 (GRCh38.p14): the genome (846 MB) and the annotation, from GENCODE (ftp.ebi.ac.uk), checked against GENCODE’s checksums.".into()
        )
    );
    assert!(matches!(
        &lines[2],
        RefLine::Folder { folder, free: Some(212_000_000_000) } if folder == "/home/someone/.sandhill/references"
    ));
    assert_eq!(
        downloads_line(&plan).as_deref(),
        Some(
            "Downloads come from GitHub, Nextflow’s plugin index, conda-forge, bioconda, the registries the pipeline names and GENCODE. Nothing here needs an administrator’s password."
        )
    );
    assert_eq!(
        will_happen(&lab(), &plan, 12)[1].1,
        "First, once on lab-server: Nextflow and Java (sandhill-nextflow), the pipeline and its tools’ images, the human genome, asked before anything installs or downloads."
    );
}

#[test]
fn docker_and_no_container_system() {
    let mut docker = server_plan();
    let engine = PipelineContainer {
        kind: PipelineContainerKind::Docker,
        version: Some("28.5".into()),
        path: "/usr/bin/docker".into(),
        usable: true,
        note: None,
    };
    docker.containers = PipelineContainers {
        chosen: Some(engine.clone()),
        found: vec![engine],
        problem: None,
    };
    docker.pipeline.images_folder = None;
    docker.pipeline.image_download_bytes = 0;
    assert_eq!(
        container_check(&docker).text,
        "Docker 28.5, which this account may already use: the tools run under Docker’s service."
    );
    assert_eq!(
        pipeline_lines(&docker).1.as_deref(),
        Some(
            "The tools’ images, fetched by Docker the first time each tool runs: about 7 GB in Docker’s own store, which Sandhill leaves alone."
        )
    );
    let mut none = server_plan();
    none.review = None;
    none.containers = PipelineContainers {
        chosen: None,
        found: vec![PipelineContainer {
            kind: PipelineContainerKind::Podman,
            version: Some("4.9.3".into()),
            path: "/usr/bin/podman".into(),
            usable: false,
            note: Some("Podman needs an administrator's setup.".into()),
        }],
        problem: Some(NO_CONTAINERS.into()),
    };
    none.problems = vec![PipelineProblem {
        kind: PipelineProblemKind::Containers,
        text: "No usable container system.".into(),
    }];
    let check = container_check(&none);
    assert!(!check.ok);
    assert_eq!(
        check.text,
        "No Apptainer, Singularity or Docker for this account. Podman is here, but the full pipeline doesn’t use it."
    );
    assert_eq!(
        refusals(&lab(), &none),
        vec![Refusal {
            text: "The full pipeline needs Apptainer, Singularity or Docker on this server. Its administrator can install one.".into(),
            way: Way::Quick,
        }]
    );
}

#[test]
fn a_small_server_and_too_little_disk_are_refused_with_the_numbers() {
    let bench = Device {
        label: "bench-server",
        mac: false,
    };
    let mut small = server_plan();
    small.review = None;
    small.device_cores = 8;
    small.memory_bytes = Some(32 * GIB);
    small.space[0].free_bytes = 3_400_000_000_000;
    let checks = server_checks(&small);
    assert!(!checks[0].ok);
    assert_eq!(checks[0].text, "Intel/AMD Linux, 8 cores.");
    assert!(!checks[1].ok);
    assert_eq!(checks[1].text, "32 GB of memory.");
    let texts: Vec<String> = refusals(&bench, &small)
        .into_iter()
        .map(|r| r.text)
        .collect();
    assert_eq!(
        texts,
        [
            "bench-server has 8 cores; the full pipeline needs 16.",
            "bench-server has 32 GB of memory; the full pipeline needs 64 GB.",
        ]
    );
    let mut disk_short = server_plan();
    disk_short.review = None;
    disk_short.space[0].free_bytes = 310_000_000_000;
    disk_short.space[0].enough = false;
    let refused = refusals(&lab(), &disk_short);
    assert_eq!(
        refused,
        vec![Refusal {
            text: "lab-server has 310 GB free on /data; the work folder and the results need about 480 GB, and Sandhill keeps 20 GB free. Change… can put the work folder on another disk, such as /scratch (1.6 TB free).".into(),
            way: Way::Space,
        }]
    );
    assert!(!server_checks(&disk_short)[2].ok);
    // The background program's own words for the other kinds.
    let mut names = server_plan();
    names.review = None;
    names.problems = vec![PipelineProblem {
        kind: PipelineProblemKind::Samples,
        text: "nf-core refuses the file name KO 2_R1.fastq.gz: it has a space.".into(),
    }];
    assert_eq!(
        refusals(&lab(), &names)[0].text,
        "nf-core refuses the file name KO 2_R1.fastq.gz: it has a space."
    );
}

#[test]
fn a_run_waiting_for_another_runs_star_index() {
    let mut plan = ready_plan();
    plan.reference.star_index.state = PipelineStarIndexState::BuildingElsewhere;
    let lines = reference_lines(&lab(), &plan);
    assert_eq!(
        lines.last(),
        Some(&RefLine::Busy(
            "STAR index: another analysis’s run is building it now. This run waits for it, then uses it.".into()
        ))
    );
    assert_eq!(
        in_all(&plan),
        "Nothing to download · 2.1 TB free · about 13 hours, once the STAR index is kept"
    );
    // Named by the background program, as drawn.
    plan.reference.star_index.builder = Some("Time course".into());
    assert_eq!(
        reference_lines(&lab(), &plan).last(),
        Some(&RefLine::Busy(
            "STAR index: Time course’s run is building it now. This run waits for it, then uses it.".into()
        ))
    );
    assert_eq!(
        waiting_detail(&lab(), Some("Time course")),
        "Time course’s run is building it, once on lab-server. This run starts as soon as it is kept."
    );
    assert_eq!(
        waiting_detail(&lab(), None),
        "Another analysis’s run is building it, once on lab-server. This run starts as soon as it is kept."
    );
}

#[test]
fn running_reads_as_drawn() {
    let state = running_state();
    assert_eq!(
        top_line(&state),
        "4 of 12 samples done · 3 aligning · 5h 20m so far · about 9h 10m left"
    );
    assert_eq!(
        footer_running(&state),
        "Full pipeline running · 5h 20m so far"
    );
    assert_eq!(
        rail_line(&state).as_deref(),
        Some("Full pipeline · 4 of 12 samples done")
    );
    assert_eq!(
        rail_beside(&state).as_deref(),
        Some("Quick count in use · full pipeline: 4 of 12 samples done")
    );
    let rows: Vec<&str> = state.samples.iter().map(row_state).collect();
    assert_eq!(
        rows,
        [
            "Done",
            "Done",
            "Done",
            "Done",
            "Measuring quality",
            "Counting",
            "Aligning",
            "Trying again with more memory",
            "Aligning",
            "Aligning",
            "Trimming",
            "Checking the reads",
        ]
    );
    assert!(!setup_matters(&state));
    assert_eq!(
        reference_ready(&human(), &state, "2026-12-14"),
        "Human reference GENCODE 50: STAR index built today, and kept for later runs."
    );
    // The kept index's receipt says when and how long, as drawn.
    let mut built = state.clone();
    built.star_built_on = Some("2026-12-14".into());
    built.star_build_seconds = Some(3840);
    assert_eq!(
        reference_ready(&human(), &built, "2026-12-14"),
        "Human reference GENCODE 50: STAR index built today in 1h 04m, and kept for later runs."
    );
    assert_eq!(
        reference_ready(&human(), &built, "2026-12-15"),
        "Human reference GENCODE 50: STAR index built on 2026-12-14 in 1h 04m, and kept for later runs."
    );
    let images = images_state();
    assert_eq!(
        top_line(&images),
        "0 of 12 samples done · 4 trimming · 38m 20s so far"
    );
    assert!(setup_matters(&images));
    let lines: Vec<(Mark, String)> = images
        .setup
        .iter()
        .filter_map(|l| setup_line(l, &lab(), "nf-core/rnaseq 3.28.0", "human"))
        .collect();
    assert_eq!(
        lines,
        vec![
            (Mark::Done, "sandhill-nextflow: made.".to_string()),
            (
                Mark::Done,
                "nf-core/rnaseq 3.28.0: fetched, with its two plugins.".to_string()
            ),
            (
                Mark::Busy,
                "Getting the tools’ images: 3.1 GB of about 7 GB".to_string()
            ),
            (
                Mark::Busy,
                "Building the STAR index, once on lab-server".to_string()
            ),
            (
                Mark::Waiting,
                "Keeping the STAR index for later runs".to_string()
            ),
        ]
    );
    let last = last_state();
    assert_eq!(
        top_line(&last),
        "12 of 12 samples done · adding up the counts · 15h 50m so far"
    );
    assert_eq!(footer_running(&last), "Full pipeline: adding up the counts");
    assert_eq!(
        rail_line(&last).as_deref(),
        Some("Full pipeline · adding up the counts")
    );
    assert_eq!(
        study_row(PipelineStudyStep::ComparingSamples),
        "Comparing the samples"
    );
    let mut setting_up = running_state();
    setting_up.stage = PipelineStage::InstallingNextflow;
    assert_eq!(
        top_line(&setting_up),
        "Setting up: making sandhill-nextflow"
    );
    assert_eq!(
        footer_running(&setting_up),
        "Setting up: making sandhill-nextflow"
    );
    assert_eq!(rail_line(&setting_up).as_deref(), Some("Setting up"));
    assert_eq!(
        then_line(&lab(), true),
        "Then the pipeline, its tools’ images and, once on lab-server, the STAR index."
    );
    let mut waiting = running_state();
    waiting.stage = PipelineStage::WaitingForStarIndex;
    waiting.elapsed_seconds = 12 * 60 + 30;
    assert_eq!(
        top_line(&waiting),
        "Waiting for the STAR index · 12m 30s so far"
    );
    assert_eq!(
        footer_running(&waiting),
        "Full pipeline: waiting for the STAR index"
    );
    assert_eq!(
        rail_line(&waiting).as_deref(),
        Some("Waiting for the STAR index")
    );
    assert_eq!(
        continued_line(38).as_deref(),
        Some("Continued: 38 finished steps were reused.")
    );
    assert_eq!(continued_line(0), None);
    assert_eq!(
        STOP_QUESTION,
        ("Stop the pipeline?", "Finished steps are kept.")
    );
}

#[test]
fn stopped_and_failed_read_as_drawn() {
    let stopped = stopped_state();
    assert_eq!(stopped_line(&stopped), "Stopped. 4 of 12 samples are done.");
    assert_eq!(
        STOPPED_BY_YOU,
        "You stopped the pipeline. Finished steps are kept; Continue Counting reuses them."
    );
    assert_eq!(
        stopped_footer(&stopped),
        "The pipeline stopped: 4 of 12 samples are done."
    );
    assert_eq!(
        rail_line(&stopped).as_deref(),
        Some("Stopped: 4 of 12 done")
    );
    assert_eq!(
        work_after_stop(186_000_000_000, "/data/projects/KO vs WT/work"),
        "The work folder keeps the finished steps: 186 GB in /data/projects/KO vs WT/work."
    );
    let mut failed = stopped_state();
    failed.stage = PipelineStage::Failed;
    failed.completed_samples = 7;
    assert_eq!(
        failed_line(&failed),
        "The pipeline stopped. 7 of 12 samples are done."
    );
    let mut early = PipelineRunState {
        stage: PipelineStage::Failed,
        samples: (0..12)
            .map(|ix| sample(ix, PipelineSampleStage::Waiting))
            .collect(),
        ..Default::default()
    };
    assert_eq!(
        failed_line(&early),
        "The pipeline stopped before its first step."
    );
    early.reused_steps = 3;
    assert_eq!(
        failed_line(&early),
        "The pipeline stopped. 0 of 12 samples are done."
    );

    let memory = failure(
        PipelineFailureKind::Memory,
        Some("KO_2"),
        Some("STAR"),
        "STAR ran out of memory aligning KO_2. The server has 64 GB; the pipeline could use 56 GB.",
        "nf-core already tried again with more memory.",
        &[PipelineAction::UseQuickCount, PipelineAction::OtherServer],
    );
    let shown = super::failure(&memory, &failed, &lab(), None);
    assert_eq!(
        shown.message.as_deref(),
        Some(
            "STAR ran out of memory aligning KO_2. The server has 64 GB; the pipeline could use 56 GB."
        )
    );
    assert_eq!(
        shown.advice.as_deref(),
        Some(
            "nf-core already tried again with all the memory there is. The quick count needs far less; or count on a server with more memory."
        )
    );
    assert_eq!(shown.buttons, vec![Button::UseQuickCount]);
    assert_eq!(shown.footer, "STAR ran out of memory aligning KO_2.");
    assert!(!shown.resume);
    assert_eq!(
        failed_reason("KO_2", std::slice::from_ref(&memory)).as_deref(),
        Some("out of memory")
    );

    let disk = failure(
        PipelineFailureKind::Disk,
        None,
        None,
        "Stopped: the disk with the work folder has 20 GB left.",
        "Free some space on the disk with /data/work, then Continue Counting.",
        &[PipelineAction::FreeSpace, PipelineAction::Continue],
    );
    let shown = super::failure(&disk, &failed, &lab(), None);
    assert_eq!(
        shown.top,
        Some((
            "Stopped: the disk with the work folder has 20 GB left. Free some space, then Continue Counting.".into(),
            Some("7 of 12 samples are done. Sandhill stopped the run before the disk filled, so nothing is damaged.".into())
        ))
    );
    assert_eq!(shown.buttons, vec![Button::FreeSpace]);
    assert_eq!(
        shown.footer,
        "Stopped: the disk with the work folder has 20 GB left."
    );
    assert!(shown.resume);

    let mut step = failure(
        PipelineFailureKind::StepFailed,
        Some("KO_3"),
        Some("Qualimap"),
        "Qualimap failed for KO_3.",
        "nf-core let the running steps finish, then stopped.",
        &[
            PipelineAction::LeaveOut,
            PipelineAction::Continue,
            PipelineAction::ShowStepLog,
        ],
    );
    step.step_log = Some("/data/work/ab/12/.command.log".into());
    let shown = super::failure(&step, &failed, &lab(), None);
    assert_eq!(
        shown.message.as_deref(),
        Some(
            "Qualimap failed on KO_3. The pipeline let the steps that were running finish, then stopped."
        )
    );
    assert_eq!(
        shown.advice.as_deref(),
        Some(
            "Leave KO_3 out, then Continue Counting: finished steps are reused. The step’s own log says what went wrong."
        )
    );
    assert_eq!(
        shown.buttons,
        vec![
            Button::LeaveOut,
            Button::StepLog("/data/work/ab/12/.command.log".into())
        ]
    );
    assert_eq!(
        Button::StepLog(String::new()).label(),
        "Show the Step’s Log"
    );
    assert_eq!(shown.footer, "Qualimap failed on KO_3.");
    assert_eq!(
        failed_reason("KO_3", std::slice::from_ref(&step)).as_deref(),
        Some("Qualimap stopped")
    );

    let containers = failure(
        PipelineFailureKind::Containers,
        None,
        None,
        "Apptainer wouldn't start the pipeline's tools for this account.",
        "",
        &[PipelineAction::ShowLog, PipelineAction::UseQuickCount],
    );
    let shown = super::failure(
        &containers,
        &early,
        &lab(),
        Some(PipelineContainerKind::Apptainer),
    );
    assert_eq!(
        shown.message.as_deref(),
        Some("Apptainer couldn’t start the pipeline’s tools for this account.")
    );
    assert_eq!(
        shown.advice.as_deref(),
        Some(
            "Ask lab-server’s administrator whether Apptainer may run containers for your account; Show Log has Apptainer’s own words to send them. The quick count needs no containers."
        )
    );
    assert_eq!(
        shown.footer,
        "Apptainer couldn’t start the pipeline’s tools."
    );
    assert_eq!(shown.buttons, vec![Button::UseQuickCount]);

    let restarted = failure(
        PipelineFailureKind::Restarted,
        None,
        None,
        "The full pipeline stopped when the server restarted. 7 of 12 samples are done.",
        "Continue Counting reuses the finished steps.",
        &[PipelineAction::Continue],
    );
    let shown = super::failure(&restarted, &failed, &lab(), None);
    assert_eq!(
        shown.top,
        Some((
            "The pipeline stopped when the server restarted. 7 of 12 samples are done.".into(),
            Some("Continue Counting reuses the finished steps.".into())
        ))
    );
    assert_eq!(
        shown.footer,
        "The pipeline stopped when the server restarted."
    );

    let network = failure(
        PipelineFailureKind::Network,
        None,
        None,
        "The pipeline, a plugin or a tool's image couldn't be fetched.",
        "Check this server's connection.",
        &[PipelineAction::TryAgain, PipelineAction::ShowLog],
    );
    let shown = super::failure(&network, &failed, &lab(), None);
    assert_eq!(
        shown.message.as_deref(),
        Some("The pipeline, a plugin or a tool’s image couldn’t be fetched.")
    );
    assert_eq!(shown.buttons, vec![Button::TryAgain]);
    assert!(!shown.resume);

    // A tool's image, as drawn: the server named, and why.
    let mut fetch = failure(
        PipelineFailureKind::Network,
        None,
        Some("Qualimap"),
        "This server couldn't fetch the image for Qualimap: the registry stopped answering.",
        "Check this server's connection to the image registries, then Try Again.",
        &[PipelineAction::TryAgain, PipelineAction::ShowLog],
    );
    fetch.image = Some("https://depot.galaxyproject.org/singularity/qualimap:2.3".into());
    fetch.reason = Some(sandhill_proto::PipelineFailureReason::RegistryTimeout);
    let shown = super::failure(&fetch, &failed, &lab(), None);
    assert_eq!(
        shown.message.as_deref(),
        Some("lab-server couldn’t fetch the image for Qualimap: the registry stopped answering.")
    );
    assert_eq!(
        shown.footer,
        "lab-server couldn’t fetch the image for Qualimap."
    );
    assert_eq!(shown.advice, None);
    assert_eq!(shown.buttons, vec![Button::TryAgain]);

    // A damaged file named, with the background program's way forward.
    let mut damaged = failure(
        PipelineFailureKind::DamagedFastq,
        Some("KO_2"),
        None,
        "KO_2_R2.fastq.gz ends in the middle of a read. It was probably not copied completely.",
        "Copy it again and check it against the facility's checksum, then Continue Counting: finished steps are reused. Or leave KO_2 out.",
        &[PipelineAction::LeaveOut, PipelineAction::ShowLog],
    );
    damaged.file = Some("KO_2_R2.fastq.gz".into());
    damaged.reason = Some(sandhill_proto::PipelineFailureReason::Truncated);
    let shown = super::failure(&damaged, &failed, &lab(), None);
    assert_eq!(
        shown.message.as_deref(),
        Some(
            "KO_2_R2.fastq.gz ends in the middle of a read. It was probably not copied completely."
        )
    );
    assert_eq!(
        shown.advice.as_deref(),
        Some(
            "Copy it again and check it against the facility’s checksum, then Continue Counting: finished steps are reused. Or leave KO_2 out."
        )
    );

    let tools = failure(
        PipelineFailureKind::Tools,
        None,
        None,
        "Nextflow couldn't start its Java.",
        "Check and repair sandhill-nextflow, then Continue Counting.",
        &[PipelineAction::RepairTools, PipelineAction::Continue],
    );
    let shown = super::failure(&tools, &failed, &lab(), None);
    assert_eq!(
        shown.message.as_deref(),
        Some("Nextflow couldn’t start its Java.")
    );
    assert_eq!(shown.buttons, vec![Button::Repair]);
    assert_eq!(Button::Repair.label(), "Check and Repair");
    assert!(shown.resume);
}

#[test]
fn done_reads_as_drawn() {
    let done = done_state();
    assert_eq!(
        done_sentence(&done),
        "Counted 12 of 12 samples with the full pipeline in 16h 42m: 28.1 to 34.2 million read pairs each, 84% to 93% of them aligned."
    );
    assert_eq!(rail_line(&done), None);
    let mut eleven = done.clone();
    eleven.missing_samples = vec!["KO_2".into()];
    assert_eq!(
        done_sentence(&eleven),
        "Counted 11 of 12 samples with the full pipeline in 16h 42m. KO_2 is left out."
    );
    assert_eq!(
        left_out_footer(&eleven),
        "11 of 12 samples counted: KO_2 left out."
    );
    let mut both = eleven.clone();
    both.left_out = vec![GuidedLeftOut {
        sample: "KO_3".into(),
        reason: "Qualimap failed".into(),
    }];
    assert_eq!(
        done_sentence(&both),
        "Counted 10 of 12 samples with the full pipeline in 16h 42m. KO_2 and KO_3 are left out."
    );
    assert_eq!(
        low_mapping_line("KO_2", Some(3.0), "human"),
        "KO_2 isn’t in the count table: only 3% of its reads aligned to the human genome, and nf-core leaves out samples under 5%. Is KO_2 from another organism?"
    );
    assert_eq!(
        go_on_line(11, false),
        "Or go on without it: Continue uses the other 11."
    );
    assert_eq!(
        COUNTS_FROM_STAR,
        "The counts are Salmon’s estimates from STAR’s alignments, added up to genes and rounded to whole numbers; the report says so."
    );
    assert_eq!(
        NEXT_STEP_NOTE,
        "Read quality, the next step: how well each sample’s reads were trimmed and aligned, and where they fell on the genome."
    );
    assert_eq!(
        star_kept_line(
            "/scratch/sandhill-references/human-50/star-2.7.11b-rnaseq-3.28.0",
            &lab(),
            3600
        ),
        "STAR index: kept in /scratch/sandhill-references, so the next run on lab-server starts about an hour sooner."
    );
    assert_eq!(KEPT_HEADING, "Files the run kept");
    assert_eq!(
        alignments_line("results/pipeline/star_salmon"),
        "A BAM file per sample with its index, and coverage files, in results/pipeline/star_salmon. They open in a genome browser such as IGV."
    );
    assert_eq!(
        work_line("/data/projects/KO vs WT/work"),
        "Nextflow’s working files, in /data/projects/KO vs WT/work. The counts don’t need them; only Continue Counting would."
    );
}

#[test]
fn deleting_is_asked_in_its_row_in_the_approved_words() {
    use sandhill_proto::PipelineDeleteKind as K;
    assert_eq!(
        delete_button(K::WorkFolder, 412_000_000_000),
        "Delete the Work Folder (412 GB)…"
    );
    assert_eq!(
        delete_button(K::Alignments, 52_000_000_000),
        "Delete the Alignments (52.0 GB)…"
    );
    assert_eq!(
        delete_question(K::Alignments, 52_000_000_000, "results/pipeline/star_salmon", true),
        (
            "Delete the alignments?",
            "52.0 GB in results/pipeline/star_salmon are deleted. Making them again means running the pipeline again.".into()
        )
    );
    assert_eq!(
        delete_question(K::WorkFolder, 412_000_000_000, "/data/projects/KO vs WT/work", true),
        (
            "Delete the work folder?",
            "412 GB in /data/projects/KO vs WT/work are deleted. Continue Counting won’t be possible after.".into()
        )
    );
    assert_eq!(
        delete_question(
            K::WorkFolder,
            186_000_000_000,
            "/data/projects/KO vs WT/work",
            false
        )
        .1,
        "186 GB in /data/projects/KO vs WT/work are deleted. The next start begins from the start."
    );
    assert_eq!(
        deleting_line(Some(100)),
        "Deleting the work folder · 1m 40s so far"
    );
    assert_eq!(
        deleting_detail(Some(412_000_000_000), "/data/projects/KO vs WT/work"),
        "412 GB in /data/projects/KO vs WT/work. It runs as a job: you can go on meanwhile."
    );
    assert_eq!(
        deleted(K::WorkFolder, 412_000_000_000, Some("/data")),
        ("Work folder deleted", "412 GB freed on /data.".into())
    );
    assert_eq!(
        leave_out_question("KO_3", 11),
        (
            "Leave out KO_3?".into(),
            "Continue Counting counts the other 11 samples; KO_3’s files stay where they are."
                .into()
        )
    );
}

#[test]
fn small_helpers() {
    assert_eq!(span(3600), "an hour");
    assert_eq!(round_size(7_360_000_000), "7 GB");
    assert_eq!(round_size(32_000_000_000), "32 GB");
    assert_eq!(round_size(845_600_000), "846 MB");
    assert_eq!(round_size(2_100_000_000_000), "2.1 TB");
    assert_eq!(
        curly("KO_2's reads didn't pass"),
        "KO_2’s reads didn’t pass"
    );
    assert_eq!(first_sentence("One. Two."), "One.");
    assert_eq!(listed(&["a".into(), "b".into(), "c".into()]), "a, b and c");
    assert_eq!(organism_word(ReadsOrganism::Mouse), "mouse");
}
