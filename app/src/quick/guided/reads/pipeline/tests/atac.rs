//! The approved peak-finding drawings, rendered without a window.

use sandhill_proto::{
    ATAC_COUNTS, AtacAssignment, AtacGroupProgress, AtacKeptFile, AtacOutputs, AtacProgress,
    AtacReferenceFile, AtacReview, AtacSample, AtacSampleProgress, PipelineBwaIndex,
    PipelineSetupLine, PipelineSetupStep, PipelineStepState, PipelineStudyRow, PipelineStudyStep,
    ReadsToolsState,
};

use super::*;
use crate::quick::guided::reads::reference_send::Transfer;

const NAMES: [&str; 4] = ["GM12878_1", "GM12878_2", "K562_1", "K562_2"];

fn all(app: &Headless, id: &str, lines: &[&str]) {
    for line in lines {
        let expected = if let Some(exact) = line.strip_prefix('/') {
            format!("text:{exact}")
        } else {
            crate::quick::guided::reads::tests::text_contains(line)
        };
        assert!(has(app, &format!("id:{id} >> {expected}")), "{id}: {line}");
    }
}

fn drawing_atac(id: &str, guide: PipelineGuide) -> View {
    let page = PipelinePage {
        device: lab(),
        organism: "human".into(),
        samples: 4,
        input_bytes: 18_600_000_000,
        groups_ready: true,
        guide: &guide,
        finished: false,
        cores: signal("16".into()),
        genes: None,
        wide: true,
        pills: None,
        way_line: false,
        second: false,
        now: 1000,
        library: None,
        release: ("nf-core/atacseq".into(), "2.2.0dev".into()),
        reference: Some(human()),
        container: Some(PipelineContainerKind::Apptainer),
        star_built_here: false,
        chip: None,
    };
    drawn(
        id,
        view::body(&page, &actions()),
        view::footer(&page, &actions()),
    )
}

fn plan(index: PipelineStarIndexState) -> PipelinePlan {
    let mut plan = if index == PipelineStarIndexState::Kept {
        ready_plan()
    } else {
        server_plan()
    };
    plan.pipeline.name = "nf-core/atacseq".into();
    plan.pipeline.release = "2.2.0dev".into();
    plan.pipeline.commit = "73155d2b59d37f521e3f00228d559031d2e7847f".into();
    plan.minimum_cores = 8;
    plan.minimum_memory_bytes = 32_000_000_000;
    plan.tools.state = ReadsToolsState::Ready;
    plan.atac = Some(AtacReview {
        samples: vec![],
        bwa_index: PipelineBwaIndex {
            state: index,
            folder: "/scratch/refs/bwa".into(),
            version: "0.7.19".into(),
            bytes: (index == PipelineStarIndexState::Kept).then_some(5_400_000_000),
            built_on: (index == PipelineStarIndexState::Kept).then(|| "2026-12-14".into()),
            built_by: (index == PipelineStarIndexState::Kept).then(|| "gm12878-k562".into()),
            build_bytes: 6_000_000_000,
            build_seconds: 5400,
            builder: (index == PipelineStarIndexState::BuildingElsewhere)
                .then(|| "gm12878-pilot".into()),
            builder_started_at: (index == PipelineStarIndexState::BuildingElsewhere)
                .then(|| super::super::run::now().saturating_sub(2400)),
        },
        reference_files: ["ENCFF356LFX", "ENCFF766FGL"]
            .into_iter()
            .map(|asset| AtacReferenceFile {
                label: asset.into(),
                path: format!("/scratch/refs/{asset}.bed.gz"),
                source: format!("https://www.encodeproject.org/files/{asset}/"),
                sha256: None,
                bytes: None,
                ready: true,
            })
            .collect(),
        read_length: Some(100),
        macs_gsize: Some(2_820_945_813),
        mito_name: Some("chrM".into()),
        warnings: vec![],
        chip: None,
    });
    plan
}

#[component]
fn Reviews() -> impl IntoElement {
    let first = plan(PipelineStarIndexState::BuiltByThisRun);
    let mut files = reviewing(first.clone());
    files.show_files = true;
    let mut no_container = first.clone();
    no_container.review = None;
    no_container.containers.chosen = None;
    let mut small = first.clone();
    small.device_cores = 6;
    small.memory_bytes = Some(24_000_000_000);
    view()
        .child(drawing_atac("atac-before", before(first.clone())))
        .child(drawing_atac("atac-first", reviewing(first)))
        .child(drawing_atac("atac-files", files))
        .child(drawing_atac(
            "atac-ready",
            reviewing(plan(PipelineStarIndexState::Kept)),
        ))
        .child(drawing_atac("atac-no-containers", reviewing(no_container)))
        .child(drawing_atac("atac-small-server", reviewing(small)))
        .child(drawing_atac(
            "atac-wait-bwa",
            reviewing(plan(PipelineStarIndexState::BuildingElsewhere)),
        ))
}

#[test]
fn peak_review_draws_first_ready_waiting_and_refused_start() {
    let mut app = headless::<Reviews>(16000.);
    app.wait_for_within("id:atac-first >> id:pipeline-review", LIMIT)
        .unwrap();
    all(
        &app,
        "atac-before",
        &[
            "BWA aligns them",
            "What this step makes",
            "Set Up and Find Peaks",
        ],
    );
    all(
        &app,
        "atac-first",
        &[
            "73155d2",
            "ENCFF356LFX",
            "ENCFF766FGL",
            "BWA index: built by this run",
            "2,820,945,813",
            "chrM",
            "8 cores, 32 GB",
        ],
    );
    all(
        &app,
        "atac-files",
        &[
            "Hide the Files",
            "samplesheet.csv",
            "params.yaml",
            "sandhill.config",
            "run-pipeline.sh",
        ],
    );
    all(
        &app,
        "atac-ready",
        &["BWA index: kept", "Find Peaks", "Find the Peaks"],
    );
    all(
        &app,
        "atac-no-containers",
        &[
            "Show What Was Checked",
            "Find the peaks needs a container system",
        ],
    );
    assert!(!has(&app, "id:atac-no-containers >> id:pipeline-use-quick"));
    all(
        &app,
        "atac-small-server",
        &[
            "below the first estimate of 8 cores and 32 GB",
            "Set Up and Find Peaks",
        ],
    );
    app.press("id:atac-small-server >> id:pipeline-review-run")
        .unwrap();
    all(
        &app,
        "atac-wait-bwa",
        &["gm12878-pilot’s run", "This run waits for it"],
    );
}

pub(super) fn state(stages: &[PipelineSampleStage], stage: PipelineStage) -> PipelineRunState {
    let mut state = done_state();
    state.stage = stage;
    state.counts = (stage == PipelineStage::Done).then(|| ATAC_COUNTS.into());
    state.completed_samples = stages
        .iter()
        .filter(|&&stage| stage == PipelineSampleStage::Done)
        .count();
    state.samples = stages
        .iter()
        .enumerate()
        .map(|(ix, &stage)| {
            let group = if ix < 2 { "GM12878" } else { "K562" };
            let replicate = ix as u32 % 2 + 1;
            let assignment = AtacAssignment {
                sample: NAMES[ix].into(),
                group: group.into(),
                replicate,
                ..Default::default()
            };
            let mut row = sample(ix, stage);
            row.name = NAMES[ix].into();
            row.atac = Some(AtacSampleProgress {
                sample: AtacSample {
                    assignment,
                    pipeline_group: group.into(),
                    pipeline_replicate: replicate,
                },
                usable_fragments: Some(26_600_000),
                peaks: (stage == PipelineSampleStage::Done)
                    .then_some([96_412, 88_960, 104_233, 98_600][ix]),
            });
            row
        })
        .collect();
    state.elapsed_seconds = 8 * 3600 + 12 * 60;
    state.star_index = None;
    state.can_continue = matches!(stage, PipelineStage::Failed | PipelineStage::Stopped);
    state.setup.clear();
    state.study = [
        PipelineStudyStep::GroupTracks,
        PipelineStudyStep::ConsensusRegions,
        PipelineStudyStep::ComparingSamples,
        PipelineStudyStep::MakingReport,
    ]
    .into_iter()
    .map(|step| PipelineStudyRow {
        step,
        state: PipelineStepState::Waiting,
    })
    .collect();
    let file = |path: &str| AtacKeptFile {
        path: path.into(),
        label: "Test".into(),
        sample: None,
        group: None,
        bytes: 1_600_000_000,
        control: None,
        scale: None,
    };
    state.atac = Some(AtacProgress {
        bwa_index: Some("/scratch/sandhill-references/human-50/bwa".into()),
        bwa_build_seconds: Some(5220),
        groups: vec![
            AtacGroupProgress {
                group: "GM12878".into(),
                state: PipelineStepState::Running,
            },
            AtacGroupProgress {
                group: "K562".into(),
                state: PipelineStepState::Waiting,
            },
        ],
        outputs: (stage == PipelineStage::Done).then(|| AtacOutputs {
            region_count: 148_206,
            peaks: vec![file("results/pipeline/bwa/GM12878_REP1.narrowPeak")],
            genome: Some(file("results/pipeline/genome/genome.fa")),
            ..Default::default()
        }),
        ..Default::default()
    });
    state
}

fn running(stages: &[PipelineSampleStage]) -> PipelineGuide {
    PipelineGuide {
        state: Some(state(stages, PipelineStage::Running)),
        ..Default::default()
    }
}

#[component]
fn AtacRunTableWidth() -> impl IntoElement {
    let state = state(&[PipelineSampleStage::Done; 4], PipelineStage::Running);
    view()
        .w(crate::quick::guided::reads::tests::default_table_viewport())
        .child(view::rows(&state, false, true))
}

#[test]
fn run_table_fits_at_the_default_width_including_the_study_rows() {
    let mut app = headless::<AtacRunTableWidth>(400.);
    app.wait_for_within("id:pipeline-rows", LIMIT).unwrap();
    for cell in [
        "id:pipeline-rows",
        "id:pipeline-headings >> text:Read pairs",
        "id:pipeline-headings >> text:Usable fragments",
        "id:pipeline-progress-2 >> text:104,233",
    ] {
        let layout = app
            .screen()
            .layout(cell)
            .unwrap()
            .unwrap_or_else(|| panic!("{cell} is laid out"));
        assert!(!layout.clipped, "{cell}: {layout:?}");
    }
}

#[component]
fn Runs() -> impl IntoElement {
    use PipelineSampleStage as S;
    use PipelineSetupStep as U;
    use PipelineStepState as T;
    let mut setup = running(&[S::Trimming, S::Checking, S::Checking, S::Waiting]);
    let pending = setup.state.as_mut().unwrap();
    pending.atac.as_mut().unwrap().image_counts = Some((14, 25));
    pending.setup = [
        (U::InstallingNextflow, T::Done),
        (U::FetchingPipeline, T::Done),
        (U::GettingImages, T::Running),
        (U::PreparingReference, T::Done),
        (U::BuildingBwaIndex, T::Running),
    ]
    .into_iter()
    .map(|(step, state)| PipelineSetupLine {
        step,
        state,
        bytes: Some(2_600_000_000),
        total_bytes: Some(4_500_000_000),
    })
    .collect();
    let mut working = running(&[S::Done, S::Done, S::FindingPeaks, S::Filtering]);
    working.state.as_mut().unwrap().study[0].state = T::Running;
    let mut continued = running(&[S::Done, S::Done, S::FindingPeaks, S::FindingPeaks]);
    continued.continued = true;
    continued.state.as_mut().unwrap().reused_steps = 46;
    let mut last = running(&[S::Done; 4]);
    last.state.as_mut().unwrap().study[2].state = T::Running;
    view()
        .child(drawing_atac("atac-setup", setup))
        .child(drawing_atac("atac-running", working.clone()))
        .child(drawing_atac(
            "atac-stop-ask",
            PipelineGuide {
                stop_asked: true,
                ..working
            },
        ))
        .child(drawing_atac(
            "atac-stopped",
            PipelineGuide {
                state: Some(state(
                    &[S::Done, S::Done, S::FindingPeaks, S::Filtering],
                    PipelineStage::Stopped,
                )),
                stopped_by_you: true,
                ..Default::default()
            },
        ))
        .child(drawing_atac("atac-continued", continued))
        .child(drawing_atac("atac-last", last))
}

#[test]
fn peak_progress_shows_setup_rows_stop_continue_and_last_steps() {
    let mut app = headless::<Runs>(7500.);
    app.wait_for_within("id:atac-setup >> id:pipeline-setup", LIMIT)
        .unwrap();
    all(
        &app,
        "atac-setup",
        &[
            "14 of 25",
            "Reference prepared",
            "Building the BWA index for the human genome",
            "Then keeping it for later runs.",
            "Checking the reads",
        ],
    );
    all(
        &app,
        "atac-running",
        &[
            "1 finding peaks · 1 filtering",
            "/Finding peaks",
            "/Filtering",
            "Running: GM12878 · Waiting: K562",
            "Usable fragments",
        ],
    );
    all(
        &app,
        "atac-stop-ask",
        &["Stop the pipeline?", "Finished steps are kept.", "Cancel"],
    );
    all(
        &app,
        "atac-stopped",
        &[
            "Continue Finding Peaks",
            "Stopped. 2 of 4 samples are done.",
            "The work folder keeps the finished steps",
        ],
    );
    all(
        &app,
        "atac-continued",
        &["46 finished steps were reused", "since you continued"],
    );
    all(
        &app,
        "atac-last",
        &[
            "the study’s last steps",
            "Consensus regions and counts",
            "Comparing the samples",
            "Making the report",
        ],
    );
}

const FAILURES: [(PipelineFailureKind, &str, &str); 10] = [
    (
        PipelineFailureKind::TooFewReads,
        "K562_2 had fewer than 10,000 reads or read pairs left after trimming.",
        "Leave Out a Sample…",
    ),
    (
        PipelineFailureKind::NoPeaks,
        "No open places were found in K562_2.",
        "Show the Step’s Log",
    ),
    (
        PipelineFailureKind::GroupTrackMemory,
        "Making one track for GM12878 ran out of memory.",
        "Continue Without Group Tracks",
    ),
    (
        PipelineFailureKind::Tools,
        "Nextflow couldn’t load the pinned ATAC-seq pipeline or its plugin.",
        "Check and Repair",
    ),
    (
        PipelineFailureKind::Memory,
        "MACS3 ran out of memory finding peaks in K562_2.",
        "Use a server with more memory.",
    ),
    (
        PipelineFailureKind::Disk,
        "Stopped: the disk with the work folder has 20 GB left.",
        "Free Up Space",
    ),
    (
        PipelineFailureKind::DamagedFastq,
        "A FASTQ file ends in the middle of a read.",
        "Leave Out a Sample…",
    ),
    (
        PipelineFailureKind::Containers,
        "Apptainer couldn’t start the pipeline’s tools for this account.",
        "The server’s administrator can tell what to change.",
    ),
    (
        PipelineFailureKind::Network,
        "lab-server couldn’t fetch the image for MACS3",
        "Try Again",
    ),
    (
        PipelineFailureKind::Restarted,
        "The pipeline stopped when the server restarted.",
        "Continue Finding Peaks",
    ),
];

#[component]
fn Failures() -> impl IntoElement {
    let mut root = view();
    for (i, (kind, text, _)) in FAILURES.into_iter().enumerate() {
        let mut state = state(
            &[
                PipelineSampleStage::Done,
                PipelineSampleStage::Done,
                PipelineSampleStage::Done,
                PipelineSampleStage::Failed,
            ],
            PipelineStage::Failed,
        );
        let mut issue = sandhill_proto::PipelineFailure {
            kind,
            sample: Some("K562_2".into()),
            message: text.into(),
            advice: "Continue Finding Peaks reuses the finished steps.".into(),
            actions: vec![PipelineAction::Continue],
            step_log: Some("/work/.command.log".into()),
            step: None,
            tool: None,
            file: None,
            reason: None,
            image: None,
        };
        if kind == PipelineFailureKind::Network {
            issue.tool = Some("MACS3".into());
        }
        state.failures.push(issue);
        root = root.child(drawing_atac(
            &format!("atac-failure-{i}"),
            PipelineGuide {
                state: Some(state),
                ..Default::default()
            },
        ));
    }
    root
}

#[test]
fn all_ten_peak_failures_have_their_drawn_way_forward() {
    let mut app = headless::<Failures>(12000.);
    app.wait_for_within("id:atac-failure-0 >> id:pipeline-page", LIMIT)
        .unwrap();
    for (i, (_, text, action)) in FAILURES.into_iter().enumerate() {
        let id = format!("atac-failure-{i}");
        all(&app, &id, &[text, action, "Show Log"]);
        assert!(!has(&app, &format!("id:{id} >> id:pipeline-use-quick")));
    }
    all(
        &app,
        "atac-failure-2",
        &["Each sample keeps its own track."],
    );
    assert!(!has(&app, "id:atac-failure-1 >> id:pipeline-continue"));
    assert!(!has(&app, "id:atac-failure-4 >> id:pipeline-continue"));
}

fn reference_stop() -> PipelineRunState {
    let mut state = state(&[PipelineSampleStage::Waiting; 4], PipelineStage::Failed);
    state.work_folder = None;
    state
        .failures
        .push(super::super::words::tests::reference_download_failure());
    state
}

#[component]
fn ReferenceFailure() -> impl IntoElement {
    let stopped = reference_stop();
    let mut closing = stopped.clone();
    closing.terminal_running = true;
    closing.can_continue = false;
    view()
        .child(drawing_atac(
            "atac-reference-closing",
            PipelineGuide {
                state: Some(closing),
                ..Default::default()
            },
        ))
        .child(drawing_atac(
            "atac-reference-stopped",
            PipelineGuide {
                state: Some(stopped),
                ..Default::default()
            },
        ))
}

#[test]
fn an_early_reference_failure_offers_continue_finding_peaks_when_the_worker_exits() {
    let mut state = reference_stop();
    assert!(!super::super::run::needs_follow(&state));
    state.terminal_running = true;
    state.can_continue = false;
    assert!(super::super::run::needs_follow(&state));

    let mut app = headless::<ReferenceFailure>(2800.);
    app.wait_for_within("id:atac-reference-stopped >> id:pipeline-continue", LIMIT)
        .unwrap();
    all(
        &app,
        "atac-reference-stopped",
        &[
            "The pipeline stopped before its first step.",
            "Sandhill couldn’t connect to ftp.ebi.ac.uk after 3 tries",
            "The problem could be with the site or the server’s network.",
            "gencode.v50.chr_patch_hapl_scaff.annotation.gtf.gz",
            "GRCh38.primary_assembly.genome.fa.gz",
            "in /scratch/refs/human-50/sources",
            "Then select Continue Finding Peaks.",
            "/Continue Finding Peaks",
            "Change…",
        ],
    );
    assert!(!has(
        &app,
        "id:atac-reference-closing >> id:pipeline-continue"
    ));
    assert!(!has(
        &app,
        &format!(
            "id:atac-reference-stopped >> {}",
            crate::quick::guided::reads::tests::text_contains("Continue Counting")
        ),
    ));
}

/// The card's presses on the ATAC-seq page, by name.
static PRESSED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

fn drawing_card(id: &str, transfer: Transfer) -> View {
    let guide = PipelineGuide {
        state: Some(reference_stop()),
        reference_transfer: Some(transfer),
        ..Default::default()
    };
    let page = PipelinePage {
        device: lab(),
        organism: "human".into(),
        samples: 4,
        input_bytes: 18_600_000_000,
        groups_ready: true,
        guide: &guide,
        finished: false,
        cores: signal("16".into()),
        genes: None,
        wide: true,
        pills: None,
        way_line: false,
        second: false,
        now: 1000,
        library: None,
        release: ("nf-core/atacseq".into(), "2.2.0dev".into()),
        reference: Some(human()),
        container: Some(PipelineContainerKind::Apptainer),
        star_built_here: false,
        chip: None,
    };
    let mut a = actions();
    a.transfer = Rc::new(|action| PRESSED.lock().unwrap().push(format!("{action:?}")));
    a.resume = Rc::new(|| PRESSED.lock().unwrap().push("pipeline resume".into()));
    drawn(id, view::body(&page, &a), view::footer(&page, &a))
}

#[component]
fn SendCard() -> impl IntoElement {
    view()
        .child(drawing_card("atac-send-checking", Transfer::Checking))
        .child(drawing_card(
            "atac-sending",
            Transfer::Sending {
                received: 512_000_000,
                bytes: 974_357_307,
                stopping: false,
            },
        ))
        .child(drawing_card("atac-sent", Transfer::Ready))
}

#[test]
fn the_reference_card_opens_in_place_and_continues_finding_peaks() {
    let mut app = headless::<ReferenceFailure>(2800.);
    app.wait_for_within("id:atac-reference-stopped >> id:pipeline-send", LIMIT)
        .unwrap();
    all(
        &app,
        "atac-reference-stopped",
        &[
            "/Download on This Mac and Send",
            "Download on This Mac and Send brings the missing files from this Mac (974 MB).",
        ],
    );

    let mut app = headless::<SendCard>(2400.);
    app.wait_for_within("id:atac-sent >> id:reads-reference-transfer", LIMIT)
        .unwrap();
    for id in ["atac-send-checking", "atac-sending", "atac-sent"] {
        // In place of the failure, with the step's title; the footer
        // steps aside.
        all(
            &app,
            id,
            &["/Find the peaks", "/Download on This Mac and Send"],
        );
        assert!(!has(&app, &format!("id:{id} >> id:pipeline-send")));
        assert!(!has(&app, &format!("id:{id} >> id:pipeline-continue")));
        assert!(!has(&app, &format!("id:{id} >> id:pipeline-show-log")));
    }
    all(
        &app,
        "atac-sending",
        &["Sending to lab-server · 512 MB of 974 MB"],
    );
    all(
        &app,
        "atac-sent",
        &[
            "lab-server checked the files against their pinned checksums. Continue Finding Peaks uses them.",
            "/Continue Finding Peaks",
        ],
    );
    assert!(!has(
        &app,
        &format!(
            "id:atac-sent >> {}",
            crate::quick::guided::reads::tests::text_contains("Continue Counting")
        ),
    ));
    // Its Continue goes to the pipeline's card, which continues the run.
    PRESSED.lock().unwrap().clear();
    app.press("id:atac-sent >> id:reads-send-continue").unwrap();
    assert_eq!(*PRESSED.lock().unwrap(), ["Continue"]);
}

#[component]
fn Finished() -> impl IntoElement {
    let done = state(&[PipelineSampleStage::Done; 4], PipelineStage::Done);
    let mut one = state(&[PipelineSampleStage::Done], PipelineStage::Done);
    one.counts = None;
    let mut deleting = done.clone();
    deleting.work_folder.as_mut().unwrap().deleting = true;
    let done = PipelineGuide {
        state: Some(done),
        ..Default::default()
    };
    view()
        .child(drawing_atac("atac-done", done.clone()))
        .child(drawing_atac(
            "atac-ask-work",
            PipelineGuide {
                asking: Some(Asking::Delete(PipelineDeleteKind::WorkFolder)),
                ..done.clone()
            },
        ))
        .child(drawing_atac(
            "atac-deleting-work",
            PipelineGuide {
                state: Some(deleting),
                deleting_since: Some(900),
                ..Default::default()
            },
        ))
        .child(drawing_atac(
            "atac-deleted-work",
            PipelineGuide {
                freed: vec![(PipelineDeleteKind::WorkFolder, 96_000_000_000)],
                work_disk: Some("/data".into()),
                ..done
            },
        ))
        .child(drawing_atac(
            "atac-one",
            PipelineGuide {
                state: Some(one),
                ..Default::default()
            },
        ))
}

#[test]
fn peak_handover_keeps_files_and_finishes_even_for_one_sample() {
    let mut app = headless::<Finished>(8200.);
    app.wait_for_within("id:atac-done >> id:pipeline-kept", LIMIT)
        .unwrap();
    all(
        &app,
        "atac-done",
        &[
            "88,960 to 104,233 peaks",
            "148,206 consensus regions",
            "Open Table",
            "Alignments",
            "Tracks and peaks",
            "Genome copy",
            "Delete the Work Folder",
        ],
    );
    all(
        &app,
        "atac-ask-work",
        &[
            "Delete the work folder?",
            "Continue Finding Peaks won’t be possible",
            "Cancel",
            "/Delete",
        ],
    );
    all(
        &app,
        "atac-deleting-work",
        &[
            "Deleting the work folder · 1m 40s so far",
            "You can go on meanwhile.",
            "Continue",
        ],
    );
    all(
        &app,
        "atac-deleted-work",
        &[
            "96.0 GB freed on /data",
            "Nextflow’s record of it are deleted",
        ],
    );
    all(
        &app,
        "atac-one",
        &[
            "Found peaks in GM12878_1",
            "96,412 peaks",
            "no region counts or FRiP",
            "Start an Analysis…",
            "Ready to continue",
        ],
    );
    assert!(!has(&app, "id:atac-one >> id:atac-open-counts"));
}
