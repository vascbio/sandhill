//! CUT&RUN's and CUT&Tag's review, drawn as `review` and `review-spike` in
//! `docs/design/ui/chip-cut/phase3-drawings.html` (approved on 2026-12-09),
//! rendered without a window.

use sandhill_proto::{
    AtacAssignment, AtacReferenceFile, AtacReview, AtacSample, ChipChoice, ChipControlKind,
    ChipMethod, ChipSpikeIn, ChipTarget, PipelineBwaIndex, PipelineStudyStep,
};

use super::*;

/// The Henikoff lab's K562 CTCF CUT&RUN, each replicate with its own IgG.
fn cut_plan(spike_in: ChipSpikeIn) -> PipelinePlan {
    let mut plan = ready_plan();
    plan.pipeline.name = "nf-core/cutandrun".into();
    let mut samples = Vec::new();
    for (name, control, replicate) in [
        ("K562_CTCF_rep1", Some("K562_IgG_rep1"), 1),
        ("K562_CTCF_rep2", Some("K562_IgG_rep2"), 2),
        ("K562_IgG_rep1", None, 1),
        ("K562_IgG_rep2", None, 2),
    ] {
        samples.push(AtacSample {
            assignment: AtacAssignment {
                sample: name.into(),
                group: if control.is_some() {
                    "K562".into()
                } else {
                    String::new()
                },
                replicate: if control.is_some() { replicate } else { 0 },
                antibody: control.map(|_| "CTCF".into()),
                control: control.map(str::to_owned),
                control_kind: control.is_none().then_some(ChipControlKind::Igg),
            },
            pipeline_group: if control.is_some() {
                "K562".into()
            } else {
                format!("K562_IgG_{replicate}")
            },
            pipeline_replicate: if control.is_some() { replicate } else { 1 },
        });
    }
    let mut reference_files = Vec::new();
    if spike_in == ChipSpikeIn::EColi {
        reference_files.push(AtacReferenceFile {
            label: "Spike-in genome".into(),
            path: "/scratch/sandhill-references/spike-in/ecoli-k12-mg1655/GCF_000005845.2_ASM584v2_genomic.fna.gz".into(),
            source: "https://ftp.ncbi.nlm.nih.gov/genomes/all/GCF/000/005/845/GCF_000005845.2_ASM584v2/GCF_000005845.2_ASM584v2_genomic.fna.gz".into(),
            bytes: Some(1_379_902),
            ready: false,
            sha256: None,
        });
    }
    plan.atac = Some(AtacReview {
        samples,
        bwa_index: PipelineBwaIndex {
            state: PipelineStarIndexState::Kept,
            folder: "/scratch/sandhill-references/human-50/bowtie2-2.4.4".into(),
            version: "2.4.4".into(),
            bytes: Some(4_185_662_197),
            built_on: Some("2026-12-09".into()),
            built_by: Some("k562-h3k4me3".into()),
            build_bytes: 0,
            build_seconds: 0,
            builder: None,
            builder_started_at: None,
        },
        reference_files,
        read_length: Some(25),
        macs_gsize: None,
        mito_name: Some("chrM".into()),
        warnings: vec![],
        chip: Some(ChipChoice {
            method: ChipMethod::CutRun,
            antibody: "CTCF".into(),
            target: ChipTarget::Factor,
            spike_in,
        }),
    });
    plan
}

/// The same study with Input DNA for controls (Q1229): MACS2's peaks.
fn input_plan() -> PipelinePlan {
    let mut plan = cut_plan(ChipSpikeIn::None);
    if let Some(atac) = plan.atac.as_mut() {
        for sample in &mut atac.samples {
            if sample.assignment.is_control() {
                sample.assignment.control_kind = Some(ChipControlKind::InputDna);
            }
        }
        atac.macs_gsize = Some(2_913_022_398);
    }
    plan
}

fn drawing_cut(id: &str, plan: PipelinePlan) -> View {
    let guide = PipelineGuide {
        plan: Some(plan),
        reviewing: true,
        ..Default::default()
    };
    let page = PipelinePage {
        device: lab(),
        organism: "human".into(),
        samples: 4,
        input_bytes: 2_200_000_000,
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
        release: ("nf-core/cutandrun".into(), "3.3.0dev".into()),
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

#[component]
fn CutPages() -> impl IntoElement {
    view()
        .child(drawing_cut("cut-review", cut_plan(ChipSpikeIn::None)))
        .child(drawing_cut("cut-spike", cut_plan(ChipSpikeIn::EColi)))
        .child(drawing_cut("cut-input", input_plan()))
}

fn all(app: &Headless, id: &str, lines: &[&str], none: &[&str]) {
    for line in lines {
        let query = format!(
            "id:{id} >> {}",
            crate::quick::guided::reads::tests::text_contains(line)
        );
        assert!(has(app, &query), "{id}: {line}");
    }
    for line in none {
        let query = format!(
            "id:{id} >> {}",
            crate::quick::guided::reads::tests::text_contains(line)
        );
        assert!(!has(app, &query), "{id} still says: {line}");
    }
}

#[test]
fn the_cut_and_run_review_says_bowtie2_seacr_and_the_spike_in_as_drawn() {
    let mut app = headless::<CutPages>(7000.);
    app.wait_for_within("id:cut-review >> id:pipeline-review", LIMIT)
        .unwrap();
    app.wait_for_within("id:cut-spike >> id:pipeline-review", LIMIT)
        .unwrap();
    all(
        &app,
        "cut-review",
        &[
            "The kept Bowtie2 index is used, so nothing is built.",
            "nf-core/cutandrun 3.3.0dev with nf-core’s defaults, without its heat maps",
            "CTCF, a transcription factor. SEACR finds each sample’s peaks against its IgG, with nf-core’s stringent setting:",
            "K562_CTCF_rep1 against K562_IgG_rep1 · K562_CTCF_rep2 against K562_IgG_rep2.",
            "SEACR compares each sample with half its IgG’s signal",
            "No spike-in was named in Your reads",
            "Each sample’s peaks from SEACR, found against its IgG, and CTCF’s merged peaks. SEACR gives no summit",
            "Coverage per sample and per control, scaled to 1 million fragments, for the Signal tab.",
            "counted by Sandhill once nf-core has ended; controls have none.",
            "Sandhill counts the fragments in the peaks from them.",
            "Sizes and times are measured on Sandhill’s CUT&RUN and CUT&Tag runs",
            "about 14 times the reads and 17 GB more",
        ],
        &[
            "BWA",
            "Sizes, times and the server line (8 cores, 32 GB) are first estimates",
        ],
    );
    all(
        &app,
        "cut-spike",
        &[
            "E. coli DNA, named in Your reads: each sample and control is scaled by its reads from the E. coli genome",
            "fetched once, 1.4 MB, and checked against the checksum Sandhill ships",
            "Coverage per sample and per control, scaled by its reads from E. coli DNA, for the Signal tab.",
        ],
        &[
            "SEACR compares each sample with half its IgG’s signal",
            "BWA",
        ],
    );
    // Input DNA (Q1229, Q1233, Q1235, as drawn in
    // `docs/design/ui/chip-cut/input-controls-page.html`).
    app.wait_for_within("id:cut-input >> id:pipeline-review", LIMIT)
        .unwrap();
    all(
        &app,
        "cut-input",
        &[
            "Bowtie2 aligns them to the human genome, and MACS2 finds each sample’s narrow peaks against its Input DNA, as for ChIP-seq.",
            "duplicates are left out of the Input DNA only, as nf-core does.",
            "CTCF, a transcription factor. MACS2 finds each sample’s narrow peaks against its Input DNA, q below 0.01, nf-core’s default:",
            "K562_CTCF_rep1 against K562_IgG_rep1 · K562_CTCF_rep2 against K562_IgG_rep2.",
            "A broad histone mark gets broad peaks instead (broad cutoff 0.1), as the ChIP-seq Guide does.",
            "Each sample’s narrow peaks from MACS2, found against its Input DNA, and CTCF’s merged peaks",
        ],
        &["SEACR", "half its IgG’s signal"],
    );
    let checks = super::super::words::server_checks(&cut_plan(ChipSpikeIn::None));
    assert!(
        checks.iter().any(|check| check
            .text
            .ends_with("; Bowtie2 uses up to about 6 GB for the human genome.")),
        "{:?}",
        checks.iter().map(|check| &check.text).collect::<Vec<_>>()
    );
}

/// A CUT&RUN run with its study rows, Sandhill's count last.
#[component]
fn CutRunTable() -> impl IntoElement {
    let mut state = running_state();
    state.samples = (0..2)
        .map(|ix| {
            let mut row = sample(ix, PipelineSampleStage::Aligning);
            row.name = format!("K562_CTCF_rep{}", ix + 1);
            row
        })
        .collect();
    state.study = [
        PipelineStudyStep::ConsensusRegions,
        PipelineStudyStep::ComparingSamples,
        PipelineStudyStep::MakingReport,
        PipelineStudyStep::CountingFragments,
    ]
    .into_iter()
    .map(|step| sandhill_proto::PipelineStudyRow {
        step,
        state: sandhill_proto::PipelineStepState::Waiting,
    })
    .collect();
    view()
        .w(crate::quick::guided::reads::tests::default_table_viewport())
        .child(view::rows(&state, false, true))
        // The same label with all the room it wants, to compare widths.
        .child(
            view().w(px(2000.)).flex_row().child(
                crate::quick::guided::reads::view::cell_text(
                    "Counting the fragments in the peaks · Sandhill, after nf-core",
                )
                .test_id("whole-label"),
            ),
        )
}

/// The count's study row was cut off at the table's width on the CTCF run
/// (2026-12-09): its label now has the room it needs.
#[test]
fn the_counts_study_row_is_not_cut_off() {
    let mut app = headless::<CutRunTable>(600.);
    app.wait_for_within("id:pipeline-rows", LIMIT).unwrap();
    let query = format!(
        "id:pipeline-study-3 >> {}",
        crate::quick::guided::reads::tests::text_contains(
            "Counting the fragments in the peaks · Sandhill, after nf-core"
        )
    );
    let label = app.screen().layout(&query).unwrap().expect("laid out");
    // Laid out as wide as the whole label: not shortened with "…".
    let whole = app
        .screen()
        .layout("id:whole-label")
        .unwrap()
        .expect("laid out")
        .bounds
        .size
        .width
        .0;
    assert!(
        label.bounds.size.width.0 + 1.0 >= whole,
        "{label:?} for {whole}"
    );
}
