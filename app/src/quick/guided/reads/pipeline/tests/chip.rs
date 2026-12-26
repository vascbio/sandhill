//! ChIP-seq's run, drawn as `running` and `review` in
//! `docs/design/ui/chip-cut/phase1-drawings.html` (approved on
//! 2026-12-08), rendered without a window.

use sandhill_proto::{
    AtacAssignment, AtacReview, AtacSample, AtacSampleProgress, ChipChoice, ChipControlKind,
    ChipMethod, ChipTarget, PipelineBwaIndex, ReadsSpace,
};

use super::*;

/// K562 and GM12878 CTCF with their inputs: samples first, then controls.
pub(super) fn chip_state(stages: &[PipelineSampleStage; 8]) -> PipelineRunState {
    let names = [
        ("K562_CTCF_1", "K562", Some("K562_input_1")),
        ("K562_CTCF_2", "K562", Some("K562_input_2")),
        ("GM12878_CTCF_1", "GM12878", Some("GM12878_input_1")),
        ("GM12878_CTCF_2", "GM12878", Some("GM12878_input_2")),
        ("K562_input_1", "", None),
        ("K562_input_2", "", None),
        ("GM12878_input_1", "", None),
        ("GM12878_input_2", "", None),
    ];
    let mut state = running_state();
    state.completed_samples = stages
        .iter()
        .filter(|&&s| s == PipelineSampleStage::Done)
        .count();
    state.samples = names
        .iter()
        .zip(stages)
        .enumerate()
        .map(|(ix, (&(name, group, control), &stage))| {
            let mut row = sample(ix % 4, stage);
            row.name = name.into();
            let assignment = AtacAssignment {
                sample: name.into(),
                group: group.into(),
                replicate: if control.is_some() {
                    ix as u32 % 2 + 1
                } else {
                    0
                },
                antibody: control.map(|_| "CTCF".into()),
                control: control.map(str::to_owned),
                control_kind: control.is_none().then_some(ChipControlKind::InputDna),
            };
            row.atac = Some(AtacSampleProgress {
                sample: AtacSample {
                    assignment,
                    pipeline_group: group.into(),
                    pipeline_replicate: 1,
                },
                usable_fragments: Some(15_900_000),
                peaks: (control.is_some() && stage == PipelineSampleStage::Done).then_some(52_310),
            });
            row
        })
        .collect();
    state
}

#[test]
fn the_run_counts_samples_and_controls_apart() {
    use PipelineSampleStage as S;
    let state = chip_state(&[
        S::Done,
        S::Done,
        S::FindingPeaks,
        S::Filtering,
        S::Done,
        S::Done,
        S::Done,
        S::Aligning,
    ]);
    let top = super::super::atac::top_line(&state, false);
    assert!(
        top.starts_with(
            "2 of 4 samples and 3 of 4 controls done · 1 finding peaks · 1 filtering · 1 aligning"
        ),
        "{top}"
    );
    assert_eq!(
        super::super::atac::footer_running(&state),
        "Finding peaks · 5h 20m so far"
    );
    assert_eq!(
        super::super::atac::rail_line(&state).as_deref(),
        Some("2 of 4 samples done")
    );
}

#[component]
fn ChipRunTable() -> impl IntoElement {
    use PipelineSampleStage as S;
    let state = chip_state(&[
        S::Done,
        S::Done,
        S::FindingPeaks,
        S::Filtering,
        S::Done,
        S::Done,
        S::Done,
        S::Aligning,
    ]);
    view()
        .w(crate::quick::guided::reads::tests::default_table_viewport())
        .child(view::rows(&state, false, true))
}

#[test]
fn the_run_table_puts_each_samples_control_beside_it_and_the_controls_under_them() {
    let mut app = headless::<ChipRunTable>(600.);
    app.wait_for_within("id:pipeline-rows", LIMIT).unwrap();
    for query in [
        "id:pipeline-headings >> text:Control",
        "id:pipeline-headings >> text:Reads",
        "id:pipeline-headings >> text:Usable reads",
        "id:pipeline-progress-0 >> text:K562_input_1",
        "id:pipeline-progress-0 >> text:52,310",
        "id:pipeline-controls >> text:Controls",
        "id:pipeline-progress-4 >> text:K562_input_1",
    ] {
        assert!(has(&app, query), "{query}");
    }
}

fn chip_plan(target: ChipTarget) -> PipelinePlan {
    let mut plan = ready_plan();
    plan.pipeline.name = "nf-core/chipseq".into();
    let mut samples = Vec::new();
    for (name, control) in [
        ("K562_CTCF_1", Some("K562_input_1")),
        ("K562_CTCF_2", Some("K562_input_2")),
        ("K562_input_1", None),
        ("K562_input_2", None),
    ] {
        samples.push(AtacSample {
            assignment: AtacAssignment {
                sample: name.into(),
                group: if control.is_some() {
                    "K562".into()
                } else {
                    String::new()
                },
                replicate: 1,
                antibody: control.map(|_| "CTCF".into()),
                control: control.map(str::to_owned),
                control_kind: control.is_none().then_some(ChipControlKind::InputDna),
            },
            pipeline_group: "K562".into(),
            pipeline_replicate: 1,
        });
    }
    plan.atac = Some(AtacReview {
        samples,
        bwa_index: PipelineBwaIndex {
            state: PipelineStarIndexState::Kept,
            folder: "/scratch/refs/bwa".into(),
            version: "0.7.19".into(),
            bytes: Some(5_400_000_000),
            built_on: Some("2026-12-06".into()),
            built_by: Some("gm12878-k562".into()),
            build_bytes: 0,
            build_seconds: 0,
            builder: None,
            builder_started_at: None,
        },
        reference_files: vec![],
        read_length: Some(36),
        macs_gsize: Some(2_708_135_512),
        mito_name: None,
        warnings: vec![],
        chip: Some(ChipChoice {
            method: ChipMethod::ChipSeq,
            antibody: "CTCF".into(),
            target,
            spike_in: Default::default(),
        }),
    });
    plan
}

#[test]
fn the_review_says_samples_against_controls_and_sharp_or_wide_peaks() {
    let plan = chip_plan(ChipTarget::Factor);
    let head = super::super::words::review_head(&lab(), &plan, 4);
    assert!(
        head.starts_with(
            "Find peaks in 2 samples against 2 controls with nf-core/chipseq on lab-server"
        ),
        "{head}"
    );
    let sharp = super::super::words::explanation(
        "nf-core/chipseq",
        "2.2.0dev",
        "human",
        Some(ChipTarget::Factor),
        false,
    );
    assert!(
        sharp.contains(
            "defaults and sharp peaks, without its profile figures: Trim Galore trims each sample’s and each control’s reads"
        ),
        "{sharp}"
    );
    assert!(
        sharp.contains("finds each sample’s peaks against its control"),
        "{sharp}"
    );
    let wide = super::super::words::explanation(
        "nf-core/chipseq",
        "2.2.0dev",
        "human",
        Some(ChipTarget::BroadMark),
        false,
    );
    assert!(
        wide.contains("defaults and wide peaks at ENCODE’s looser cut-off (p below 0.01)"),
        "{wide}"
    );
    assert_eq!(
        super::super::words::chip_counts(&chip_plan(ChipTarget::BroadMark)),
        Some((2, 2))
    );
}

#[test]
fn the_review_says_bwa_uses_up_to_about_22_gb() {
    let checks = super::super::words::server_checks(&chip_plan(ChipTarget::Factor));
    assert!(
        checks.iter().any(|check| check
            .text
            .ends_with("; BWA uses up to about 22 GB for the human genome.")),
        "{:?}",
        checks.iter().map(|check| &check.text).collect::<Vec<_>>()
    );
}

#[test]
fn apptainers_room_beside_the_images_is_said_on_its_own() {
    let mut plan = chip_plan(ChipTarget::Factor);
    plan.pipeline.image_download_bytes = 5_600_000_000;
    plan.pipeline.scratch_bytes = 9_000_000_000;
    let disk = ReadsSpace {
        path: "/scratch".into(),
        purposes: vec![super::super::words::IMAGES.into()],
        free_bytes: 1_600_000_000_000,
        needed_bytes: 14_600_000_000,
        reserve_bytes: 0,
        enough: true,
    };
    let said = super::super::words::disk_line(&disk, false, &plan);
    assert!(
        said.ends_with(
            "the tools’ images need about 6 GB, and Apptainer about 9 GB more while it converts them, the first time."
        ),
        "{said}"
    );
}

fn drawing_chip(id: &str, guide: PipelineGuide) -> View {
    let page = PipelinePage {
        device: lab(),
        organism: "human".into(),
        samples: 8,
        input_bytes: 6_100_000_000,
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
        release: ("nf-core/chipseq".into(), "2.2.0dev".into()),
        reference: Some(human()),
        container: Some(PipelineContainerKind::Apptainer),
        star_built_here: false,
        chip: Some(ChipTarget::Factor),
    };
    drawn(
        id,
        view::body(&page, &actions()),
        view::footer(&page, &actions()),
    )
}

fn after_atac(mut plan: PipelinePlan) -> PipelinePlan {
    if let Some(atac) = plan.atac.as_mut() {
        atac.bwa_index.folder =
            "/scratch/sandhill-references/human-50/bwa-0.7.19-atacseq-2.2.0dev".into();
    }
    plan.pipeline.fetched = true;
    plan.pipeline.image_download_bytes = 5_600_000_000;
    plan.pipeline.images = (0..24)
        .map(|i| sandhill_proto::PipelineImage {
            steps: vec![format!("STEP_{i}")],
            tools: Vec::new(),
            bytes: 300_000_000,
            ready: i < 6,
        })
        .collect();
    plan
}

fn done_state() -> PipelineRunState {
    let mut state = chip_state(&[PipelineSampleStage::Done; 8]);
    state.stage = PipelineStage::Done;
    state.counts = Some("results/peaks/peak_counts.tsv".into());
    state.elapsed_seconds = 2 * 3600 + 4 * 60;
    state.setup.clear();
    state.atac = Some(sandhill_proto::AtacProgress {
        bwa_index: Some("/scratch/sandhill-references/human-50/bwa-0.7.19-atacseq-2.2.0dev".into()),
        outputs: Some(sandhill_proto::AtacOutputs {
            region_count: 61_488,
            ..Default::default()
        }),
        ..Default::default()
    });
    state
}

#[component]
fn ChipPages() -> impl IntoElement {
    view()
        .child(drawing_chip(
            "chip-review",
            PipelineGuide {
                plan: Some(after_atac(chip_plan(ChipTarget::Factor))),
                reviewing: true,
                ..Default::default()
            },
        ))
        .child(drawing_chip(
            "chip-done",
            PipelineGuide {
                state: Some(done_state()),
                ..Default::default()
            },
        ))
}

fn all(app: &Headless, id: &str, lines: &[&str]) {
    for line in lines {
        let query = format!(
            "id:{id} >> {}",
            crate::quick::guided::reads::tests::text_contains(line)
        );
        assert!(has(app, &query), "{id}: {line}");
    }
}

#[test]
fn the_review_and_the_done_page_read_as_drawn() {
    let mut app = headless::<ChipPages>(6000.);
    app.wait_for_within("id:chip-review >> id:pipeline-review", LIMIT)
        .unwrap();
    all(
        &app,
        "chip-review",
        &[
            "nf-core/chipseq 2.2.0dev with nf-core’s defaults and sharp peaks, without its profile figures: Trim Galore trims each sample’s and each control’s reads",
            "the images of its tools Bulk ATAC-seq didn’t already fetch",
            "for the 2 samples and 2 controls",
            "The BWA index Bulk ATAC-seq built is used, so nothing is built.",
            "Find peaks in 2 samples against 2 controls with nf-core/chipseq on lab-server",
            "Samples and controls",
            "CTCF, a transcription factor: sharp peaks, MACS3’s narrow peaks. Each sample’s peaks are found against its control:",
            "K562_CTCF_1 against K562_input_1 · K562_CTCF_2 against K562_input_2.",
            "Bulk ATAC-seq and ChIP-seq share it.",
            "deepTools’ value for 50-base reads, the nearest to the shortest reads here (36 bases)",
            "The other 6 are there already.",
            "Peak counts",
            "Coverage per sample and per control",
        ],
    );
    all(
        &app,
        "chip-done",
        &[
            "Found peaks in 4 of 4 samples in ",
            ": 52,310 peaks each against their controls, and 61,488 merged CTCF peaks, counted in every sample.",
            "Controls",
            "Peak counts",
            "The peak counts are featureCounts’ whole numbers, one column per sample in your names. Controls have no column.",
            "BWA index: the one Bulk ATAC-seq built, kept in /scratch/sandhill-references. Nothing was built.",
            "Each peak is named by its place",
        ],
    );
}

fn stopped_with(f: sandhill_proto::PipelineFailure) -> PipelineGuide {
    use PipelineSampleStage as S;
    let mut state = chip_state(&[
        S::Done,
        S::Done,
        S::Done,
        S::Failed,
        S::Done,
        S::Done,
        S::Done,
        S::Done,
    ]);
    state.stage = PipelineStage::Stopped;
    state.can_continue = true;
    state.failures = vec![f];
    PipelineGuide {
        state: Some(state),
        ..Default::default()
    }
}

#[component]
fn ChipFailures() -> impl IntoElement {
    use sandhill_proto::PipelineAction as A;
    view()
        .child(drawing_chip(
            "chip-fail-model",
            stopped_with(failure(
                PipelineFailureKind::FragmentLength,
                Some("GM12878_CTCF_2"),
                None,
                "MACS3 couldn't find enough clear peaks in GM12878_CTCF_2 to measure its fragment length. Its antibody may have pulled down little.",
                "Continue with 200 Bases tells MACS3 that this sample's fragments are 200 bases long, nf-core's length for its tracks, and finds its peaks again; the other samples and the finished steps are kept. Or leave the sample out.",
                &[A::ContinueWithFragmentLength, A::LeaveOut, A::ShowStepLog],
            )),
        ))
        .child(drawing_chip(
            "chip-fail-nopeaks",
            stopped_with(failure(
                PipelineFailureKind::NoPeaks,
                Some("K562_CTCF_2"),
                None,
                "No peaks were found in K562_CTCF_2 against its control, K562_input_2. Its antibody may have pulled down little.",
                "Look at Read quality or leave this sample out and Continue Finding Peaks.",
                &[A::LeaveOut, A::ShowLog],
            )),
        ))
        .child(drawing_chip(
            "chip-fail-control",
            stopped_with(failure(
                PipelineFailureKind::DamagedFastq,
                Some("K562_input_2"),
                None,
                "ENCFF222INB.fastq.gz, the reads of K562_input_2, ends in the middle of a read. It was probably not copied completely.",
                "K562_CTCF_2 needs it as its control. Replace the file and Continue Finding Peaks, or choose another control for K562_CTCF_2 in Your reads.",
                &[A::ChooseControl, A::Continue, A::ShowLog],
            )),
        ))
        .child(drawing_chip(
            "chip-fail-short",
            stopped_with(failure(
                PipelineFailureKind::NoReadsAligned,
                Some("GM12878_CTCF_2"),
                None,
                "No reads of GM12878_CTCF_2 were left after aligning: its reads are 25 bases long, and BWA can't place reads shorter than about 30 bases.",
                "Leave this sample out and Continue Finding Peaks.",
                &[A::LeaveOut, A::ShowStepLog],
            )),
        ))
}

#[test]
fn the_four_new_failures_read_as_drawn_with_their_ways_forward() {
    let mut app = headless::<ChipFailures>(7000.);
    app.wait_for_within(
        "id:chip-fail-model >> id:chip-continue-with-fragment",
        LIMIT,
    )
    .unwrap();
    all(
        &app,
        "chip-fail-model",
        &[
            "The pipeline stopped. 3 of 4 samples are done.",
            "MACS3 couldn’t find enough clear peaks in GM12878_CTCF_2 to measure its fragment length.",
            "Continue with 200 Bases tells MACS3",
            "Leave Out a Sample…",
            "MACS3 couldn’t measure GM12878_CTCF_2’s fragment length.",
        ],
    );
    all(
        &app,
        "chip-fail-nopeaks",
        &[
            "No peaks were found in K562_CTCF_2 against its control, K562_input_2.",
            "Look at Read quality or leave this sample out and Continue Finding Peaks.",
            "No peaks were found in K562_CTCF_2.",
        ],
    );
    all(
        &app,
        "chip-fail-control",
        &[
            "ENCFF222INB.fastq.gz, the reads of K562_input_2, ends in the middle of a read.",
            "or choose another control for K562_CTCF_2 in Your reads.",
            "Choose Another Control…",
            "K562_input_2’s reads end in the middle of a read.",
        ],
    );
    assert!(!has(&app, "id:chip-fail-control >> id:pipeline-leave-out"));
    all(
        &app,
        "chip-fail-short",
        &[
            "No reads of GM12878_CTCF_2 were left after aligning: its reads are 25 bases long",
            "Leave this sample out and Continue Finding Peaks.",
            "No reads of GM12878_CTCF_2 were left after aligning.",
        ],
    );
    // Only the fragment length's failure continues straight away.
    for id in ["chip-fail-nopeaks", "chip-fail-short"] {
        assert!(!has(
            &app,
            &format!("id:{id} >> id:chip-continue-with-fragment")
        ));
    }
}

#[component]
fn ChipPrepared() -> impl IntoElement {
    let mut state = chip_state(&[PipelineSampleStage::Aligning; 8]);
    state.setup = vec![
        sandhill_proto::PipelineSetupLine {
            step: sandhill_proto::PipelineSetupStep::GettingImages,
            state: sandhill_proto::PipelineStepState::Running,
            bytes: Some(5_600_000_000),
            total_bytes: Some(7_500_000_000),
        },
        sandhill_proto::PipelineSetupLine {
            step: sandhill_proto::PipelineSetupStep::PreparingReference,
            state: sandhill_proto::PipelineStepState::Done,
            bytes: None,
            total_bytes: None,
        },
    ];
    drawing_chip(
        "chip-prepared",
        PipelineGuide {
            state: Some(state),
            ..Default::default()
        },
    )
}

#[test]
fn chipseqs_prepared_reference_has_no_gene_starts() {
    let mut app = headless::<ChipPrepared>(3000.);
    app.wait_for_within("id:chip-prepared >> id:pipeline-rows", LIMIT)
        .unwrap();
    all(
        &app,
        "chip-prepared",
        &[
            "Reference prepared: the annotation and ENCODE’s problem regions cut to the genome’s own sequences.",
        ],
    );
    assert!(!has(
        &app,
        &format!(
            "id:chip-prepared >> {}",
            crate::quick::guided::reads::tests::text_contains("gene starts")
        )
    ));
}

#[test]
fn images_still_coming_are_not_setting_up_once_samples_run() {
    use PipelineSampleStage as S;
    let images = sandhill_proto::PipelineSetupLine {
        step: sandhill_proto::PipelineSetupStep::GettingImages,
        state: sandhill_proto::PipelineStepState::Running,
        bytes: Some(3_964_137_503),
        total_bytes: Some(7_470_444_575),
    };
    let mut waiting = chip_state(&[S::Waiting; 8]);
    waiting.setup = vec![images.clone()];
    assert_eq!(
        super::super::atac::footer_running(&waiting),
        "Setting up: the tools’ images"
    );
    let mut running = chip_state(&[
        S::Done,
        S::Aligning,
        S::Aligning,
        S::Aligning,
        S::Done,
        S::Aligning,
        S::Aligning,
        S::Aligning,
    ]);
    running.setup = vec![images];
    assert_eq!(
        super::super::atac::footer_running(&running),
        "Finding peaks · 5h 20m so far"
    );
    assert_eq!(
        super::super::atac::rail_line(&running).as_deref(),
        Some("1 of 4 samples done")
    );
}

#[test]
fn the_run_table_copies_a_cell_under_each_column_name() {
    let mut app = headless::<ChipRunTable>(600.);
    app.wait_for_within("id:pipeline-rows", LIMIT).unwrap();
    let run = crate::quick::guided::copying::whole_table(&mut app, "id:pipeline-headings");
    assert_eq!(
        run[..2],
        [
            "Sample | Group | Control | State | Reads | Usable reads | Peaks",
            "K562_CTCF_1 | K562 | K562_input_1 | Done | 31.2 M | 15.9 M | 52,310"
        ]
    );
    assert_eq!(run[6], "K562_input_1 |  |  | Done | 31.2 M | 15.9 M | ");
    let study = crate::quick::guided::copying::whole_table(&mut app, "id:pipeline-study");
    assert_eq!(
        study[..2],
        ["The study | State", "Adding up the counts | Waiting"]
    );
}
