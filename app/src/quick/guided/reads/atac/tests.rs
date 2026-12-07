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
use crate::workbench::{Picture, Workbench, page_key};

const LIMIT: Duration = Duration::from_secs(10);
const NAMES: [&str; 4] = ["GM12878_1", "GM12878_2", "K562_1", "K562_2"];

fn app<C: Component>(height: f32) -> Headless
where
    C::Props: Default,
{
    let mut config = EngineConfig::new(nsh_testing::windowed_root::<C>());
    config.environment.os = nsh_core::platform::Os::MacOs;
    config.viewport = nsh_core::geometry::size(px(1100.), px(height));
    Headless::start(config).unwrap()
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
        })
        .collect()
}

fn reads_page(id: &str, pending: bool, from_sheet: bool, no_guess: bool, fixed: bool) -> View {
    let names: &[&str] = match (no_guess, id) {
        (true, "one-group") => &["GM12878"],
        (true, _) => &["GM12878a", "GM12878b", "K562a", "K562b"],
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
