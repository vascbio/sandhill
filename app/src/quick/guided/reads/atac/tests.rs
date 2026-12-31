//! Your reads and Read quality in the approved states, without a window.

use std::{rc::Rc, time::Duration};

use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use sandhill_proto::{
    ATAC_ATAQV, ATAC_COUNTS, ATAC_MULTIQC, AtacQualitySample, AtacSample, GuidedCheck,
    GuidedOutcome, PipelineRunState, PipelineStage, ProjectInfo, ReadsFile, ReadsLane,
    ReadsOrganism, ReadsRunState, ReadsSample,
};

use super::*;
use crate::panes::viewer;
use crate::quick::guided::reads::{
    ReadsGuide,
    pipeline::{Asking, PipelineGuide},
    view::Act,
};
use crate::quick::guided::whole_tables::LONG;
use crate::workbench::{Picture, Workbench, page_key};

const LIMIT: Duration = Duration::from_secs(10);
const NAMES: [&str; 4] = ["GM12878_1", "GM12878_2", "K562_1", "K562_2"];

fn config<C: Component>(height: f32) -> EngineConfig
where
    C::Props: Default,
{
    let mut config = EngineConfig::new(nsh_testing::windowed_root::<C>());
    config.environment.os = nsh_core::platform::Os::MacOs;
    config.viewport = nsh_core::geometry::size(px(1100.), px(height));
    config
}

fn app<C: Component>(height: f32) -> Headless
where
    C::Props: Default,
{
    crate::quick::guided::fading_tables::start(config::<C>(height))
}

fn has(app: &Headless, id: &str, line: &str) {
    let query = format!("id:{id} >> {}", super::super::tests::text_contains(line));
    assert!(app.screen().matches(&query).unwrap(), "{query}");
}

fn sample(name: &str, lanes: usize) -> ReadsSample {
    let lane = |n: usize| {
        let file = |r| ReadsFile {
            path: format!("/data/encode-atac/{name}_S1_L00{n}_R{r}_001.fastq.gz"),
            bytes: 1_160_000_000,
        };
        ReadsLane {
            run: None,
            lane: n.to_string(),
            read1: file(1),
            read2: Some(file(2)),
        }
    };
    ReadsSample {
        name: name.into(),
        included: true,
        lanes: (1..=lanes).map(lane).collect(),
        sample_name: None,
        kit: None,
        expected_cells: None,
        experiment: None,
    }
}

fn groups(names: &[&str], no_guess: bool) -> Vec<AtacAssignment> {
    names
        .iter()
        .copied()
        .enumerate()
        .map(|(i, name)| AtacAssignment {
            sample: name.into(),
            group: if no_guess {
                name
            } else if i < 2 {
                "GM12878"
            } else {
                "K562"
            }
            .into(),
            replicate: if no_guess { 1 } else { (i % 2 + 1) as u32 },
            ..Default::default()
        })
        .collect()
}

fn reads_page(id: &str, pending: bool, from_sheet: bool, no_guess: bool, fixed: bool) -> View {
    let names: &[&str] = match (no_guess, id) {
        (true, "one-group") => &["GM12878"],
        (true, _) => &["GM12878a", "GM12878b", "K562a", "K562b"],
        (false, "long") => &LONG,
        (false, _) => &NAMES,
    };
    let selection = ReadsSelection {
        organism: ReadsOrganism::Human,
        reference: None,
        samples: names
            .iter()
            .copied()
            .map(|n| sample(n, if from_sheet { 1 } else { 2 }))
            .collect(),
        sample_sheet: from_sheet.then(|| "/data/encode-atac/encode-atac.csv".into()),
    };
    let mut draft = Draft::new(
        selection,
        AtacReadGroups {
            assignments: groups(names, no_guess),
            needs_confirmation: pending,
            chip: None,
        },
    );
    draft.from_sheet = from_sheet;
    let guide = ReadsGuide {
        state: Some(ReadsRunState::default()),
        ..Default::default()
    };
    let page = inputs::Page {
        draft: &draft,
        guide: &guide,
        fixed,
        name: signal(String::new()),
        planned: None,
        compared: &[],
    };
    let actions = crate::quick::guided::reads::tests::reads_actions();
    let nothing: Act = Rc::new(|| {});
    view()
        .test_id(id)
        .child(inputs::body(&page, &actions, &nothing, &nothing))
        .child(inputs::footer(&page, &actions.next))
}

#[component]
fn Reads() -> impl IntoElement {
    view()
        .child(reads_page("guess", true, false, false, false))
        .child(reads_page("confirmed", false, false, false, false))
        .child(reads_page("sheet", false, true, false, false))
        .child(reads_page("no-guess", true, false, true, false))
        .child(reads_page("one-group", true, false, true, false))
        .child(reads_page("fixed", false, false, false, true))
}

#[test]
fn your_reads_draws_guessed_confirmed_sheet_and_names_without_numbers() {
    let mut app = app::<Reads>(5000.);
    app.wait_for_within("id:guess >> id:atac-reads-table", LIMIT)
        .unwrap();
    for label in [
        "Group",
        "Replicate",
        "Paired · 2 lanes",
        "Confirm the Groups",
        "Confirm the groups to continue.",
    ] {
        has(&app, "guess", label);
    }
    assert!(app.press("id:guess >> id:guided-continue").is_err());
    has(
        &app,
        "confirmed",
        "Groups confirmed: GM12878 and K562, two replicates each.",
    );
    app.press("id:confirmed >> id:guided-continue").unwrap();
    has(
        &app,
        "sheet",
        "encode-atac.csv names each sample’s files, group and replicate: used as written.",
    );
    has(&app, "sheet", "Choose Another…");
    has(&app, "no-guess", "The names end without a number");
    has(&app, "no-guess", "Four groups of one");
    has(&app, "one-group", "One group of one");
    assert!(!app.screen().matches("id:fixed >> id:atac-group-0").unwrap());
    has(&app, "fixed", "The samples are fixed");
}

fn report(single_end: bool, one: bool) -> AtacQuality {
    let samples = NAMES[..if one { 1 } else { 4 }].iter().enumerate().map(|(i, &name)| {
        let paired = !(single_end && (i >= 2 || one));
        let flagged = i == 1 && !single_end;
        let checks = if flagged { vec![GuidedCheck {
            text: "GM12878_2: TSS enrichment is 4.7. ENCODE’s GRCh38 bands are below 5, 5–7, and above 7.".into(),
            outcome: GuidedOutcome::Fail,
        }] } else { Vec::new() };
        AtacQualitySample {
            sample: name.into(),
            paired,
            reads: Some((38_000_000 + (i * 200_000)) as u64),
            usable_fragments: Some(if i == 1 { 23_100_000 } else { 26_600_000 }),
            alignment: Some(0.986),
            mitochondrial: (paired || i == 2).then_some(0.182),
            duplicate_autosomal: (paired || i == 2).then_some(0.086),
            tss_enrichment: paired.then_some(if flagged { 4.7 } else { 14.2 }),
            frip: (!one).then_some(0.41),
            peaks: Some([96_412, 88_960, 104_233, 98_600][i]),
            fragment_sizes: if paired { vec![(50, 100), (180, 40), (390, 15)] } else { vec![] },
            tss_profile: vec![(-1750, 0.5), (25, 8.), (1750, 0.7)],
            checks,
            ..Default::default()
        }
    }).collect::<Vec<_>>();
    let mut checks = vec![GuidedCheck {
        outcome: GuidedOutcome::Pass,
        text: "Aligned: 98.6%, above ENCODE’s 95% in every sample.".into(),
    }];
    checks.extend(samples.iter().flat_map(|sample| sample.checks.clone()));
    AtacQuality {
        sentence: format!("{} samples, 38 million read pairs each.", samples.len()),
        samples,
        encode_tss: true,
        checks,
        advisories: if one {
            vec![]
        } else {
            vec![
            "GM12878_2: 23.1 million usable fragments. ENCODE’s target is 25 million per replicate.".into(),
        ]
        },
        notes: vec!["Mitochondrial reads are counted before filtering.".into()],
        table: "results/peaks/read_quality.tsv".into(),
        multiqc_report: Some(ATAC_MULTIQC.into()),
        ataqv_report: Some(ATAC_ATAQV.into()),
        figures: Vec::new(),
        figure_notes: Vec::new(),
    }
}

fn quality_page(
    id: &str,
    report: Option<AtacQuality>,
    one: bool,
    ask: bool,
    wb: &Workbench,
) -> View {
    let mut guide = PipelineGuide::default();
    if report.is_some() {
        guide.state = Some(PipelineRunState {
            stage: PipelineStage::Done,
            counts: (!one).then(|| ATAC_COUNTS.into()),
            assignment_samples: NAMES.iter().map(|n| (*n).into()).collect(),
            ..Default::default()
        });
    }
    if ask {
        guide.asking = Some(Asking::LeaveOut("GM12878_2".into()));
    }
    let samples = groups(&NAMES, false)
        .into_iter()
        .map(|assignment| AtacSample {
            pipeline_group: assignment.group.clone(),
            pipeline_replicate: assignment.replicate,
            assignment,
        })
        .collect::<Vec<_>>();
    let page = quality::Page {
        report: report.as_ref(),
        pipeline: &guide,
        samples: &samples,
        organism: ReadsOrganism::Human,
        wide: true,
        error: None,
    };
    view()
        .test_id(id)
        .child(quality::body(
            &page,
            &crate::quick::guided::reads::pipeline::tests::actions(),
            wb,
        ))
        .child(quality::footer(
            &page,
            crate::quick::view::small_button(
                "Continue",
                crate::welcome::widgets::Kind::Primary,
                true,
                || {},
            ),
        ))
}

#[component]
fn Quality() -> impl IntoElement {
    const TITLED_MULTIQC: &str =
        "results/pipeline/multiqc/narrow_peak/atac-encode-reads-analysis_multiqc_report.html";
    let wb = Workbench::new("lab-server".into());
    let project = "/data/gm12878-k562";
    wb.project.set(Some(ProjectInfo {
        path: project.into(),
        real_path: None,
        name: "gm12878-k562".into(),
        opened_ms: 0,
        exists: true,
        state: serde_json::Value::Null,
        trusted: true,
    }));
    // The report buttons use the real Viewer. Supply what the daemon would
    // return for exactly these two files so no browser or server is needed.
    wb.pages.set(
        [TITLED_MULTIQC, ATAC_ATAQV]
            .into_iter()
            .map(|path| {
                let page = crate::notebook::Page::File(format!("{project}/{path}"));
                let html = Picture::Ready("data:text/html,ATAC%20test%20report".into(), None);
                (page_key(&page), html)
            })
            .collect(),
    );
    let mut top = report(false, false);
    top.multiqc_report = Some(TITLED_MULTIQC.into());
    view()
        .child(quality_page("quality-top", Some(top), false, false, &wb))
        .child(quality_page("quality-before", None, false, false, &wb))
        .child(quality_page(
            "quality-single-end",
            Some(report(true, false)),
            false,
            false,
            &wb,
        ))
        .child(quality_page(
            "quality-one",
            Some(report(true, true)),
            true,
            false,
            &wb,
        ))
        .child(quality_page(
            "quality-leave-out",
            Some(report(false, false)),
            false,
            true,
            &wb,
        ))
        .child(view().h(px(240.)).child(viewer::pane(&wb)))
}

#[test]
fn read_quality_draws_figures_dashes_report_buttons_and_the_finished_leave_out() {
    let mut app = app::<Quality>(7500.);
    app.wait_for_within("id:quality-top >> id:atac-quality-table", LIMIT)
        .unwrap();
    for label in [
        "Fragment sizes",
        "Signal around gene starts",
        "Usable fragments per sample",
        "FRiP per sample",
        "Aligned: 98.6%",
        "23.1 million usable fragments",
        "What to look at",
        "TSS enrichment follows ENCODE’s ATAC-seq pipeline v1.8.0",
        "Open MultiQC’s Report",
        "Open ataqv’s Report",
        "Leave Out a Sample…",
        "Mitochondrial",
        "Nonduplicate",
        "TSS enrichment",
        "41%",
        quality::READY,
        "Continue",
    ] {
        has(&app, "quality-top", label);
    }
    app.press("id:quality-top >> id:atac-open-multiqc").unwrap();
    app.wait_for_within("text:multiqc_report.html", LIMIT)
        .unwrap();
    app.wait_for_within("id:viewer-page", LIMIT).unwrap();
    app.press("id:quality-top >> id:atac-open-ataqv").unwrap();
    app.wait_for_within("text:ataqv · index.html", LIMIT)
        .unwrap();
    app.wait_for_within("text:2 of 2", LIMIT).unwrap();
    app.wait_for_within("id:viewer-page", LIMIT).unwrap();
    app.press("id:viewer-back").unwrap();
    app.wait_for_within("text:multiqc_report.html", LIMIT)
        .unwrap();
    app.wait_for_within("text:1 of 2", LIMIT).unwrap();
    app.press("id:viewer-next").unwrap();
    app.wait_for_within("text:ataqv · index.html", LIMIT)
        .unwrap();
    has(
        &app,
        "quality-before",
        "Read quality opens once the peaks are found.",
    );
    has(&app, "quality-before", "Waiting for Find the peaks.");
    for label in [
        "K562_1 and K562_2 are single-end",
        "26.6 M reads",
        "91.4%",
        "—",
        "Where ataqv has no measurement for mitochondrial share",
    ] {
        has(&app, "quality-single-end", label);
    }
    assert!(
        !app.screen()
            .matches("id:quality-single-end >> id:atac-leave-out")
            .unwrap()
    );
    for label in [
        "FRiP needs two or more samples with peaks",
        "The steps after Read quality need two or more samples with peaks",
        "96,412",
    ] {
        has(&app, "quality-one", label);
    }
    has(&app, "quality-leave-out", "Leave out GM12878_2?");
    has(&app, "quality-leave-out", "The regions stay as found.");
}

#[component]
fn QualityTableWidths() -> impl IntoElement {
    let report = report(true, false);
    view()
        .child(
            view()
                .test_id("default")
                .w(crate::quick::guided::reads::tests::default_table_viewport())
                .child(quality::table(&report.samples)),
        )
        .child(
            view()
                .test_id("narrow")
                .w(px(360.0))
                .child(quality::table(&report.samples)),
        )
}

#[test]
fn read_quality_table_fits_at_the_default_width_and_scrolls_when_narrow() {
    let mut app = app::<QualityTableWidths>(400.);
    app.wait_for_within("id:default >> id:atac-quality-table", LIMIT)
        .unwrap();
    let peak = "id:atac-quality-row-2 >> text:104,233";
    for cell in [
        "id:atac-quality-headings >> text:Read pairs",
        "id:atac-quality-headings >> text:Usable fragments",
        "id:atac-quality-headings >> text:TSS enrichment",
        peak,
    ] {
        let layout = app
            .screen()
            .layout(&format!("id:default >> {cell}"))
            .unwrap()
            .unwrap_or_else(|| panic!("{cell} is laid out"));
        assert!(!layout.clipped, "{cell}: {layout:?}");
    }
    let narrow_peak = format!("id:narrow >> {peak}");
    assert!(app.screen().layout(&narrow_peak).unwrap().unwrap().clipped);
    app.scroll("id:narrow >> id:atac-quality-table", px(1200.))
        .unwrap();
    assert!(!app.screen().layout(&narrow_peak).unwrap().unwrap().clipped);
}

#[component]
fn Rail() -> impl IntoElement {
    // Numbered from 5: Experiment design comes first (question 845).
    view().children(crate::quick::guided::view::atac_later_rows(
        &crate::quick::view::gp(),
        true,
        5,
    ))
}

#[test]
fn the_seven_later_steps_are_drawn_without_actions() {
    let mut app = app::<Rail>(500.);
    app.wait_for_within("id:guided-step-11", LIMIT).unwrap();
    for (i, name) in LATER_STEPS.into_iter().enumerate() {
        let id = format!("guided-step-{}", i + 5);
        has(&app, &id, name);
        assert!(app.press(&format!("id:{id}")).is_err(), "{name}");
    }
}

// ---- ChIP-seq (drawn as `reads-ctcf`, `reads-short` and `quality-ctcf`
// in `docs/design/ui/chip-cut/phase1-drawings.html`, approved on
// 2026-12-08) ----

use sandhill_proto::{
    AtacReadGroups, ChipChoice, ChipControlKind, ChipMethod, ChipSuggestion, ChipTarget,
};

const CHIP: [(&str, &str, Option<&str>); 9] = [
    ("K562_CTCF_1", "K562", Some("K562_input_1")),
    ("K562_CTCF_2", "K562", Some("K562_input_2")),
    ("GM12878_CTCF_1", "GM12878", Some("GM12878_input_1")),
    ("GM12878_CTCF_2", "GM12878", Some("GM12878_input_2")),
    ("K562_input_1", "", None),
    ("K562_input_2", "", None),
    ("GM12878_input_1", "", None),
    ("GM12878_input_2", "", None),
    ("K562_H3K27me3_1", "K562", Some("K562_input_1")),
];

fn chip_row(i: usize) -> AtacAssignment {
    let (name, group, control) = CHIP[i];
    AtacAssignment {
        sample: name.into(),
        group: group.into(),
        replicate: if control.is_some() {
            (i % 2 + 1) as u32
        } else {
            0
        },
        antibody: control.map(|_| if i == 8 { "H3K27me3" } else { "CTCF" }.into()),
        control: control.map(str::to_owned),
        control_kind: control.is_none().then_some(ChipControlKind::InputDna),
    }
}

fn chip_page(id: &str, pending: bool, short: bool) -> View {
    chip_page_with(id, pending, short, false)
}

fn chip_page_with(id: &str, pending: bool, short: bool, ends: bool) -> View {
    chip_page_method(id, pending, short, ends, ChipMethod::ChipSeq)
}

fn chip_page_method(id: &str, pending: bool, short: bool, ends: bool, method: ChipMethod) -> View {
    chip_page_kinds(id, pending, short, ends, method, false)
}

/// With `mixed`, K562_input_1 is an IgG beside the other Inputs (Q1234).
fn chip_page_kinds(
    id: &str,
    pending: bool,
    short: bool,
    ends: bool,
    method: ChipMethod,
    mixed: bool,
) -> View {
    let named = |name: &str| match id {
        "long-chip" => format!("{name}_R1881_24h"),
        _ => name.to_string(),
    };
    let chip_row = |i: usize| {
        let row = chip_row(i);
        AtacAssignment {
            sample: named(&row.sample),
            control: row.control.as_deref().map(named),
            ..row
        }
    };
    let samples = CHIP
        .iter()
        .map(|&(name, _, _)| ReadsSample {
            name: named(name),
            included: name != "K562_H3K27me3_1" && !(short && name == "K562_CTCF_1"),
            lanes: vec![ReadsLane {
                run: None,
                lane: "1".into(),
                read1: ReadsFile {
                    path: format!("/data/encode-ctcf/{name}.fastq.gz"),
                    bytes: 800_000_000,
                },
                // The mixed page is paired, as CUT&RUN needs, so its own
                // footer line shows.
                read2: mixed.then(|| ReadsFile {
                    path: format!("/data/encode-ctcf/{name}_2.fastq.gz"),
                    bytes: 800_000_000,
                }),
            }],
            sample_name: None,
            kit: None,
            expected_cells: None,
            experiment: None,
        })
        .collect();
    let choice = ChipChoice {
        method,
        antibody: "CTCF".into(),
        target: ChipTarget::Factor,
        spike_in: Default::default(),
    };
    let mut draft = Draft::new(
        ReadsSelection {
            organism: ReadsOrganism::Human,
            reference: None,
            samples,
            sample_sheet: None,
        },
        AtacReadGroups {
            assignments: (0..8).map(chip_row).collect(),
            needs_confirmation: pending,
            chip: Some(choice.clone()),
        },
    );
    let mut unticked = vec![(
        "K562_H3K27me3_1".to_owned(),
        "Its antibody is H3K27me3; this analysis is about CTCF.".to_owned(),
    )];
    if short {
        unticked.push((
            "K562_CTCF_1".into(),
            "Its reads are 24 bases long: too short for BWA.".into(),
        ));
    }
    draft.add_suggestion(&ChipSuggestion {
        assignments: (0..9).map(chip_row).collect(),
        antibodies: vec!["CTCF".into(), "H3K27me3".into()],
        choice,
        unticked,
        read_lengths: CHIP
            .iter()
            .enumerate()
            .map(|(i, &(name, _, _))| {
                let n = if short && i == 0 {
                    24
                } else if i % 2 == 0 {
                    36
                } else {
                    51
                };
                (named(name), n)
            })
            .collect(),
        nothing_guessed: false,
        ends_differ: if ends {
            vec![(
                "GM12878_input_1".into(),
                "GM12878_input_1’s files may be two samples, not the two ends of the same reads: GM12878_input_1_1.fastq.gz’s reads are 36 bases long and GM12878_input_1_2.fastq.gz’s 100. The two ends of the same reads are as long and as many.".into(),
            )]
        } else {
            Vec::new()
        },
    });
    if mixed && let Some(field) = draft.groups.iter().find(|f| f.sample == "K562_input_1") {
        field.control_kind.set(Some(ChipControlKind::Igg));
    }
    let guide = ReadsGuide {
        state: Some(ReadsRunState::default()),
        ..Default::default()
    };
    let page = inputs::Page {
        draft: &draft,
        guide: &guide,
        fixed: false,
        name: signal(String::new()),
        planned: None,
        compared: &[],
    };
    let actions = crate::quick::guided::reads::tests::reads_actions();
    let nothing: Act = Rc::new(|| {});
    let chip = chip_inputs::ChipActions {
        edited: nothing.clone(),
        confirm: nothing.clone(),
        about: Rc::new(|_| {}),
        target: Rc::new(|_| {}),
        spike_in: Rc::new(|_| {}),
        control_kind: Rc::new(|_, _| {}),
        control: Rc::new(|_, _| {}),
        two_samples: nothing.clone(),
    };
    view()
        .test_id(id)
        .child(chip_inputs::body(&page, &actions, &chip))
        .child(chip_inputs::footer(&page, &actions.next))
}

#[component]
fn ChipReads() -> impl IntoElement {
    view()
        .child(chip_page("chip-guess", true, false))
        .child(chip_page("chip-confirmed", false, false))
        .child(chip_page("chip-short", true, true))
        .child(chip_page_with("chip-ends", true, false, true))
        .child(chip_page_method(
            "cut-short",
            false,
            true,
            false,
            ChipMethod::CutRun,
        ))
        .child(chip_page_kinds(
            "cut-mixed",
            false,
            false,
            false,
            ChipMethod::CutRun,
            true,
        ))
}

#[test]
fn chipseq_your_reads_draws_controls_antibodies_and_short_reads_as_approved() {
    let mut app = app::<ChipReads>(6400.);
    app.wait_for_within("id:chip-guess >> id:chip-reads-table", LIMIT)
        .unwrap();
    for line in [
        "Your reads",
        "Antibody",
        "Control",
        "Guess",
        "Controls",
        "Input DNA: what the antibody’s signal is measured against.",
        "This analysis is about",
        "CTCF · 4 samples",
        "H3K27me3 · 1 sample",
        "Guessed from “CTCF”: sharp peaks, and the Motifs step applies.",
        "The 1 H3K27me3 sample is left out of this analysis.",
        "K562_input_1 and K562_input_2 are the controls of K562’s samples, replicate by replicate.",
        "Every sample needs a control: nf-core/chipseq finds no peaks without one.",
        "Confirm the Groups and Controls",
        "Confirm the groups and controls to continue.",
        "4 samples and 4 controls, 6.4 GB",
    ] {
        has(&app, "chip-guess", line);
    }
    assert!(app.press("id:chip-guess >> id:guided-continue").is_err());
    has(
        &app,
        "chip-confirmed",
        "Groups, the antibody and each sample’s control confirmed.",
    );
    has(&app, "chip-confirmed", "Ready to continue");
    app.press("id:chip-confirmed >> id:guided-continue")
        .unwrap();
    has(
        &app,
        "chip-short",
        "K562_CTCF_1’s reads are 24 bases long. BWA can’t place reads shorter than about 30 bases, so none of them would be left: it is unticked. Tick it to keep it anyway.",
    );
    // CUT&RUN's Bowtie2 places 25-base reads: no BWA line (phase 3).
    has(
        &app,
        "cut-short",
        "Pick E. coli DNA if you added it to every tube",
    );
    let query = format!(
        "id:cut-short >> {}",
        super::super::tests::text_contains("BWA can’t place reads")
    );
    assert!(!app.screen().matches(&query).unwrap(), "{query}");
    // CUT&RUN with Input DNA for controls: MACS2 (Q1229, Q1233, as drawn).
    has(
        &app,
        "cut-short",
        "MACS2 finds each sample’s peaks against its Input DNA, as for ChIP-seq: SEACR’s control is an IgG.",
    );
    // IgG beside Input DNA: one kind, or no Continue (Q1234).
    has(
        &app,
        "cut-mixed",
        "Some controls are IgG and some Input DNA. nf-core/cutandrun finds a whole study’s peaks one way: make them one kind in the Antibody menu, or untick one kind.",
    );
    has(&app, "cut-mixed", "Make the controls one kind");
    assert!(app.press("id:cut-mixed >> id:guided-continue").is_err());
    // Files named _1 and _2 whose ends differ: said, with the offer (Q1109).
    has(
        &app,
        "chip-ends",
        "GM12878_input_1’s files may be two samples, not the two ends of the same reads: GM12878_input_1_1.fastq.gz’s reads are 36 bases long and GM12878_input_1_2.fastq.gz’s 100.",
    );
    has(
        &app,
        "chip-ends",
        "If they are the two ends of the same reads, leave them as they are.",
    );
    app.press("id:chip-ends >> id:chip-two-samples").unwrap();
    assert!(app.press("id:chip-guess >> id:chip-two-samples").is_err());
    // The table fits the default width without hiding its last columns.
    let layout = app
        .screen()
        .layout("id:chip-guess >> id:chip-reads-table")
        .unwrap()
        .expect("laid out");
    assert!(!layout.clipped, "{layout:?}");
}

fn chip_report() -> AtacQuality {
    let row = |name: &str, control: bool, reads: u64, usable: u64, nsc: f64, rsc: f64| {
        AtacQualitySample {
            sample: name.into(),
            reads: Some(reads),
            read_length: Some(36),
            alignment: Some(0.968),
            usable_fragments: Some(usable),
            not_duplicates: Some(if control { 0.93 } else { 0.88 }),
            frip: (!control).then_some(0.184),
            nsc: Some(nsc),
            rsc: Some(rsc),
            peaks: (!control).then_some(52_310),
            control: control.then_some(ChipControlKind::InputDna),
            fingerprint: vec![(0., 0.), (0.5, 0.2), (0.9, 0.5), (1., 1.)],
            cross_correlation: vec![(0, 0.2), (40, 0.25), (180, 0.3), (400, 0.21)],
            ..Default::default()
        }
    };
    AtacQuality {
        sentence: "4 samples and 4 controls, 10.0 to 29.9 million reads each.".into(),
        samples: vec![
            row("K562_CTCF_1", false, 19_700_000, 15_900_000, 2.41, 1.62),
            row("K562_CTCF_2", false, 16_400_000, 14_100_000, 2.86, 1.71),
            row("K562_input_1", true, 27_600_000, 22_900_000, 1.02, 0.34),
        ],
        checks: vec![GuidedCheck {
            outcome: GuidedOutcome::Pass,
            text: "Every sample has 10 million usable reads or more, and more than 1% of its reads in peaks.".into(),
        }],
        advisories: vec!["The controls’ NSC near 1 and RSC of 0.34 are as input DNA should be: it has no protein for reads to pile up around.".into()],
        notes: Vec::new(),
        table: "results/peaks/read_quality.tsv".into(),
        multiqc_report: Some(sandhill_proto::CHIP_MULTIQC.into()),
        ataqv_report: None,
        encode_tss: false,
        figures: Vec::new(),
        figure_notes: Vec::new(),
    }
}

#[component]
fn ChipQuality() -> impl IntoElement {
    let wb = Workbench::new("lab-server".into());
    let guide = PipelineGuide {
        state: Some(PipelineRunState {
            stage: PipelineStage::Done,
            counts: Some(ATAC_COUNTS.into()),
            ..Default::default()
        }),
        ..Default::default()
    };
    let samples: Vec<AtacSample> = [0, 1, 4]
        .into_iter()
        .map(|i| {
            let assignment = chip_row(i);
            AtacSample {
                pipeline_group: assignment.group.clone(),
                pipeline_replicate: assignment.replicate,
                assignment,
            }
        })
        .collect();
    let report = chip_report();
    let page = quality::Page {
        report: Some(&report),
        pipeline: &guide,
        samples: &samples,
        organism: ReadsOrganism::Human,
        wide: true,
        error: None,
    };
    view()
        .test_id("chip-quality-page")
        .child(chip_quality::body(
            &page,
            ChipTarget::Factor,
            &crate::quick::guided::reads::pipeline::tests::actions(),
            &wb,
        ))
        .child(quality::footer(
            &page,
            crate::quick::view::small_button(
                "Continue",
                crate::welcome::widgets::Kind::Primary,
                true,
                || {},
            )
            .test_id("guided-continue"),
        ))
}

#[test]
fn chipseq_read_quality_draws_its_figures_table_controls_and_continue() {
    let mut app = app::<ChipQuality>(2600.);
    app.wait_for_within("id:chip-quality-page >> id:chip-quality-table", LIMIT)
        .unwrap();
    for line in [
        "How good each library is, before its peaks are trusted",
        "Median usable reads",
        "Median reads in peaks",
        "Fingerprint",
        "Strand cross-correlation",
        "Reads in peaks",
        "Usable reads",
        "Not duplicates",
        "NSC",
        "RSC",
        "Input DNA has no peaks of its own; its numbers show the background.",
        "Every sample is single-end: fragment sizes can’t be measured",
        "Open MultiQC’s Report",
        "NSC and RSC come from the strand cross-correlation",
        "an antibody’s line should bend away from its control’s",
        // Phase 2: the steps after Read quality follow (Q1112).
        "Ready to continue",
    ] {
        has(&app, "chip-quality-page", line);
    }
    app.press("id:chip-quality-page >> id:guided-continue")
        .unwrap();
    // Each figure is drawn: none says it is unavailable.
    for note in [
        "The fingerprint is unavailable.",
        "The cross-correlation is unavailable.",
        "Reads in peaks need the merged peaks.",
        "Usable reads are unavailable.",
    ] {
        let query = format!(
            "id:chip-quality-page >> {}",
            super::super::tests::text_contains(note)
        );
        assert!(!app.screen().matches(&query).unwrap(), "{note}");
    }
    let layout = app
        .screen()
        .layout("id:chip-quality-page >> id:chip-quality-table")
        .unwrap()
        .expect("laid out");
    assert!(!layout.clipped, "{layout:?}");
    // Phase 2: Read quality leads on to Your samples (Q1112).
    assert!(
        app.screen()
            .matches("id:chip-quality-page >> id:guided-continue")
            .unwrap()
    );
}

#[test]
fn files_named_1_and_2_are_read_as_two_samples_named_after_them() {
    let file = |path: &str| ReadsFile {
        path: path.into(),
        bytes: 10,
    };
    let sample = |name: &str, read1: &str, read2: Option<&str>| ReadsSample {
        name: name.into(),
        included: true,
        lanes: vec![ReadsLane {
            run: None,
            lane: String::new(),
            read1: file(read1),
            read2: read2.map(file),
        }],
        sample_name: None,
        kit: None,
        expected_cells: None,
        experiment: None,
    };
    let selection = ReadsSelection {
        organism: ReadsOrganism::Human,
        reference: None,
        samples: vec![
            sample(
                "GM12878_CTCF",
                "/r/GM12878_CTCF_1.fq.gz",
                Some("/r/GM12878_CTCF_2.fq.gz"),
            ),
            sample("GM12878_CTCF_1", "/r/other.fq.gz", None),
            sample(
                "K562_CTCF",
                "/r/K562_CTCF_1.fq.gz",
                Some("/r/K562_CTCF_2.fq.gz"),
            ),
        ],
        sample_sheet: None,
    };
    let split = super::read_as_two(&selection, &["GM12878_CTCF".into()]);
    let rows: Vec<(&str, &str, bool)> = split
        .samples
        .iter()
        .map(|s| {
            (
                s.name.as_str(),
                s.lanes[0].read1.path.as_str(),
                s.lanes[0].read2.is_some(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            ("GM12878_CTCF_1_2", "/r/GM12878_CTCF_1.fq.gz", false),
            ("GM12878_CTCF_2", "/r/GM12878_CTCF_2.fq.gz", false),
            ("GM12878_CTCF_1", "/r/other.fq.gz", false),
            ("K562_CTCF", "/r/K562_CTCF_1.fq.gz", true),
        ]
    );
}

/// LNCaP's groups came in name order, R1881 first, so "gained" would have
/// meant more without hormone (Q1171).
#[test]
fn the_group_named_as_the_control_is_the_reference() {
    let levels = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let mut lncap = levels(&["R1881", "Vehicle"]);
    super::reference_first(&mut lncap);
    assert_eq!(lncap, ["Vehicle", "R1881"]);
    let mut dmso = levels(&["Enza", "R1881", "DMSO 0.1%"]);
    super::reference_first(&mut dmso);
    assert_eq!(dmso, ["DMSO 0.1%", "Enza", "R1881"]);
    // No name says it: the order stays.
    let mut cells = levels(&["K562", "GM12878"]);
    super::reference_first(&mut cells);
    assert_eq!(cells, ["K562", "GM12878"]);
}

/// Bulk ATAC-seq's Your reads says files named `_1` and `_2` whose ends
/// differ, with Read as Two Samples (Q1172).
#[component]
fn AtacEnds() -> impl IntoElement {
    let names = &NAMES;
    let selection = ReadsSelection {
        organism: ReadsOrganism::Human,
        reference: None,
        samples: names.iter().copied().map(|n| sample(n, 1)).collect(),
        sample_sheet: None,
    };
    let draft = Draft::new(
        selection,
        AtacReadGroups {
            assignments: groups(names, false),
            needs_confirmation: true,
            chip: None,
        },
    );
    let guide = ReadsGuide {
        state: Some(ReadsRunState::default()),
        ends_differ: vec![(
            names[0].to_owned(),
            format!(
                "{}’s files may be two samples, not the two ends of the same reads.",
                names[0]
            ),
        )],
        ..Default::default()
    };
    let page = inputs::Page {
        draft: &draft,
        guide: &guide,
        fixed: false,
        name: signal(String::new()),
        planned: None,
        compared: &[],
    };
    let actions = crate::quick::guided::reads::tests::reads_actions();
    let nothing: Act = Rc::new(|| {});
    view()
        .test_id("atac-ends")
        .child(inputs::body(&page, &actions, &nothing, &nothing))
}

#[test]
fn bulk_atacseq_offers_to_read_differing_ends_as_two_samples() {
    let mut app = app::<AtacEnds>(2400.);
    app.wait_for_within("id:atac-ends >> id:atac-reads", LIMIT)
        .unwrap();
    has(
        &app,
        "atac-ends",
        "files may be two samples, not the two ends of the same reads.",
    );
    has(
        &app,
        "atac-ends",
        "If they are the two ends of the same reads, leave them as they are.",
    );
    app.press("id:atac-ends >> id:reads-two-samples").unwrap();
}

/// Juanjose, 2026-12-16: the sample sheets and the quality tables copy with
/// their column names and a cell under each, the ticks and fields too.
#[test]
fn the_tables_copy_a_cell_under_each_column_name() {
    use crate::quick::guided::copying::whole_table;
    let mut pages = app::<Reads>(5000.);
    pages
        .wait_for_within("id:guess >> id:atac-reads-table", LIMIT)
        .unwrap();
    let guess = whole_table(&mut pages, "id:guess >> id:atac-reads-table");
    assert_eq!(
        guess[0],
        "Use | Sample | Group | Replicate | Reads | Files | Size"
    );
    assert!(guess[1].starts_with(
        "Yes | GM12878_1 | GM12878 | 1 | Paired · 2 lanes | GM12878_1_S1_L001_R1_001.fastq.gz, "
    ));
    // A file name cut with "…" on the page copies whole.
    assert!(guess[1].ends_with("GM12878_1_S1_L002_R2_001.fastq.gz | 4.6 GB"));
    assert_eq!(
        whole_table(&mut pages, "id:fixed >> id:atac-reads-table"),
        guess,
        "the same once fixed"
    );
    let mut pages = app::<QualityTableWidths>(400.);
    pages
        .wait_for_within("id:default >> id:atac-quality-table", LIMIT)
        .unwrap();
    let quality = whole_table(&mut pages, "id:default >> id:atac-quality-table");
    assert_eq!(
        quality[0],
        "Sample | Read pairs | Aligned | Usable fragments | Mitochondrial | Nonduplicate | TSS enrichment | FRiP | Peaks"
    );
    assert_eq!(
        quality[4],
        "K562_2 | 38.6 M reads | 98.6% | 26.6 M reads |  |  |  | 41% | 98,600"
    );
    let mut pages = app::<ChipReads>(6400.);
    pages
        .wait_for_within("id:chip-guess >> id:chip-reads-table", LIMIT)
        .unwrap();
    let chip = whole_table(&mut pages, "id:chip-guess >> id:chip-reads-table");
    assert_eq!(
        chip[0],
        "Use | Sample | Group | Replicate | Antibody | Control | Reads | Files | Size"
    );
    assert_eq!(
        chip[5],
        "No | K562_H3K27me3_1 | K562 | 1 | H3K27me3 | K562_input_1 | Single | K562_H3K27me3_1.fastq.gz | 800 MB"
    );
    assert_eq!(
        chip[7],
        "Yes | K562_input_1 |  |  | Input DNA |  | Single | K562_input_1.fastq.gz | 800 MB"
    );
    let mut pages = app::<ChipQuality>(2600.);
    pages
        .wait_for_within("id:chip-quality-page >> id:chip-quality-table", LIMIT)
        .unwrap();
    let quality = whole_table(&mut pages, "id:chip-quality-page >> id:chip-quality-table");
    assert_eq!(
        quality[1],
        "K562_CTCF_1 | 19.7 M | 36 | 96.8% | 15.9 M | 0.88 | 18.4% | 2.41 | 1.62 | 52,310"
    );
}

/// The three Guides' samples and their Read quality, with long names.
#[component]
fn LongNames() -> impl IntoElement {
    let long = |mut report: AtacQuality| {
        report.samples.truncate(2);
        for (row, name) in report.samples.iter_mut().zip(LONG) {
            row.sample = name.into();
        }
        report.samples
    };
    let cut = |spike: bool| {
        let mut samples = long(chip_report());
        for row in &mut samples {
            row.mitochondrial = Some(0.0312);
            row.duplicates = Some(0.1);
            row.under_120 = Some(0.62);
            row.spike_in_reads = Some(1_234_567);
            row.spike_in_share = Some(0.0312);
        }
        cut_quality::table(&samples, ChipTarget::Factor, spike)
    };
    view()
        .child(reads_page("long", true, false, false, false))
        .child(reads_page("fixed", false, false, false, true))
        .child(chip_page("long-chip", true, false))
        .child(quality::table(&long(report(true, false))))
        .child(chip_quality::table(&long(chip_report())))
        .child(cut(true))
}

#[test]
fn the_samples_and_read_quality_cut_nothing_at_any_size() {
    crate::quick::guided::whole_tables::nothing_cut(
        &[
            "id:long >> id:atac-reads-table",
            "id:fixed >> id:atac-reads-table",
            "id:long-chip >> id:chip-reads-table",
            "id:atac-quality-table",
            "id:chip-quality-table",
            "id:cut-quality-table",
        ],
        || config::<LongNames>(6000.0),
    );
}
