//! Your reads and Count the reads in each of their drawn states, drawn
//! without a window from the background program's values (the drawings'
//! screens 3, 4 and 5).

use std::rc::Rc;
use std::time::Duration;

use nsh_core::prelude::*;
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use sandhill_proto::{
    ReadsExcluded, ReadsFile, ReadsFound, ReadsIndex, ReadsLane, ReadsLayout, ReadsOrganism,
    ReadsPlan, ReadsRunState, ReadsSample, ReadsSampleProgress, ReadsSampleStage, ReadsSelection,
    ReadsSheet, ReadsSpace, ReadsStage, ReadsToolsState, ReadsTransfer,
};

use super::view::{self, CountActions, CountPage, ReadsActions, ReadsPage};
use super::words::tests::plan;
use super::words::{self, Device};
use super::{Choices, ReadsGuide, match_sheet, unexplained};
use crate::quick::guided::fading_tables::goes_on;

const GIB: u64 = 1 << 30;
const LIMIT: Duration = Duration::from_secs(10);

pub(crate) fn default_table_viewport() -> Points {
    use crate::layout::{FIRST_WINDOW, LEFT_SHARE, RIGHT_SHARE, column_widths};
    let (_, middle, _) = column_widths(FIRST_WINDOW.0, true, true, true, LEFT_SHARE, RIGHT_SHARE);
    // At this width the step navigation is a strip above the page.
    assert!(middle < crate::quick::view::GUIDE_FOLD);
    px(middle - 2.0 * crate::look::PANE_PAD_X)
}

pub(crate) fn text_contains(text: &str) -> String {
    let mut selector = String::from("text:/");
    for ch in text.chars() {
        if r"\.+*?()|[]{}^$/".contains(ch) {
            selector.push('\\');
        }
        selector.push(ch);
    }
    selector.push('/');
    selector
}

fn sample(name: &str, paired: bool) -> ReadsSample {
    let file = |r: u8| ReadsFile {
        path: format!("/data/run42/{name}_S1_R{r}_001.fastq.gz"),
        bytes: 2_400_000_000,
    };
    ReadsSample {
        sample_name: None,
        kit: None,
        expected_cells: None,
        name: name.into(),
        included: true,
        lanes: vec![ReadsLane {
            run: None,
            lane: String::new(),
            read1: file(1),
            read2: paired.then(|| file(2)),
        }],
        experiment: None,
    }
}

fn run42() -> ReadsSelection {
    ReadsSelection {
        organism: ReadsOrganism::Human,
        reference: None,
        samples: (1..=6)
            .map(|i| format!("WT_{i}"))
            .chain((1..=6).map(|i| format!("KO_{i}")))
            .map(|n| sample(&n, true))
            .collect(),
        sample_sheet: Some("/data/run42/samples.xlsx".into()),
    }
}

pub(super) fn reads_actions() -> ReadsActions {
    ReadsActions {
        organism: Rc::new(|_| {}),
        reference: Rc::new(|_| {}),
        tick: Rc::new(|_, _| {}),
        menu: Rc::new(|_| {}),
        rename_done: Rc::new(|| {}),
        rename_cancel: Rc::new(|| {}),
        sheet: Rc::new(|| {}),
        confirm: Rc::new(|_| {}),
        next: Rc::new(|| {}),
        fix: Rc::new(|_| {}),
        two_samples: Rc::new(|| {}),
        experiment: Rc::new(|_| {}),
        experiments: Rc::new(|_| {}),
        experiment_named: Rc::new(|| {}),
        experiment_cancel: Rc::new(|| {}),
    }
}

fn count_actions() -> CountActions {
    let nothing: view::Act = Rc::new(|| {});
    CountActions {
        fix: std::rc::Rc::new(|_| {}),
        map: None,
        way: Rc::new(|_| {}),
        review: nothing.clone(),
        cancel_review: nothing.clone(),
        start: nothing.clone(),
        script: nothing.clone(),
        allow: Rc::new(|_| {}),
        change: nothing.clone(),
        keep: Rc::new(|_| {}),
        apply: nothing.clone(),
        folder: nothing.clone(),
        server: nothing.clone(),
        space: nothing.clone(),
        stop_ask: nothing.clone(),
        stop_cancel: nothing.clone(),
        stop: nothing.clone(),
        resume: nothing.clone(),
        log: nothing.clone(),
        next: nothing,
        table: Rc::new(|_| {}),
    }
}

/// One drawing: a page and its footer under an id.
fn drawn(id: &str, body: View, footer: View) -> View {
    view().w(px(1000.0)).test_id(id).child(body).child(footer)
}

fn reads_page<'a>(
    selection: &'a ReadsSelection,
    guide: &'a ReadsGuide,
    mac: bool,
    rename: Signal<String>,
) -> ReadsPage<'a> {
    ReadsPage {
        device: Device {
            label: if mac { "This Mac" } else { "lab-server" },
            mac,
        },
        selection,
        folder: super::words::common_folder(selection).unwrap_or_default(),
        sheet_name: selection
            .sample_sheet
            .as_deref()
            .map(|p| super::words::file_name(p).to_string()),
        reads: guide,
        fixed: guide.started(),
        rename,
        reference_name: signal(String::new()),
        planned_missing: Vec::new(),
        experiments: true,
    }
}

fn reads_drawing(id: &str, selection: &ReadsSelection, guide: &ReadsGuide, mac: bool) -> View {
    let rename = signal(String::new());
    let page = reads_page(selection, guide, mac, rename);
    drawn(
        id,
        view::reads_body(&page, &reads_actions()),
        view::reads_footer(&page, &reads_actions()),
    )
}

fn conditions(names: &[&str]) -> ReadsSheet {
    ReadsSheet::Conditions {
        samples: names.iter().map(|s| s.to_string()).collect(),
        columns: vec!["genotype".into()],
        rows: names
            .iter()
            .map(|s| vec![if s.starts_with("WT") { "WT" } else { "KO" }.into()])
            .collect(),
    }
}

#[component]
fn YourReads() -> impl IntoElement {
    let selection = run42();
    let names: Vec<String> = selection.samples.iter().map(|s| s.name.clone()).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let found = ReadsFound {
        folder: "/data/run42".into(),
        samples: selection.samples.clone(),
        excluded: vec![ReadsExcluded {
            file: ReadsFile {
                path: "/data/run42/Undetermined_S0_R1_001.fastq.gz".into(),
                bytes: 1,
            },
            reason: "The sequencer did not assign it to a sample.".into(),
        }],
        layout: ReadsLayout::PairedEnd,
        bytes: 57_600_000_000,
    };
    let exact = ReadsGuide {
        sheet: Some(Ok(conditions(&refs))),
        found: Some(Ok(found)),
        ..Default::default()
    };
    // The sheet writes KO1 for KO_1: six guesses to confirm.
    let guessed: Vec<String> = names
        .iter()
        .map(|n| {
            if n.starts_with("KO") {
                n.replace('_', "")
            } else {
                n.clone()
            }
        })
        .collect();
    let guessed_refs: Vec<&str> = guessed.iter().map(String::as_str).collect();
    let guesses = ReadsGuide {
        sheet: Some(Ok(conditions(&guessed_refs))),
        ..Default::default()
    };
    let mut mac = ReadsSelection {
        organism: ReadsOrganism::Mouse,
        reference: None,
        samples: (1..=3)
            .map(|i| format!("WT_{i}"))
            .chain((1..=3).map(|i| format!("KO_{i}")))
            .map(|n| sample(&n, false))
            .collect(),
        sample_sheet: None,
    };
    for s in &mut mac.samples {
        for l in &mut s.lanes {
            l.read1.path = l
                .read1
                .path
                .replace("/data/run42", "/Users/someone/Documents/fastq/pilot");
            l.read1.bytes = 1_600_000_000;
        }
    }
    let mut unticked = mac.clone();
    unticked.samples[2].included = false;
    let fixed = ReadsGuide {
        state: Some(ReadsRunState {
            stage: ReadsStage::CountingSamples,
            started_at: Some(1),
            ..Default::default()
        }),
        ..Default::default()
    };
    view()
        .child(reads_drawing("found", &selection, &exact, false))
        .child(reads_drawing("guesses", &selection, &guesses, false))
        .child(reads_drawing(
            "mac",
            &unticked,
            &ReadsGuide::default(),
            true,
        ))
        .child(reads_drawing("fixed", &mac, &fixed, true))
}

fn config<C: Component>(height: f32) -> EngineConfig
where
    C::Props: Default,
{
    let mut config = EngineConfig::new(nsh_testing::windowed_root::<C>());
    config.environment.os = nsh_core::platform::Os::MacOs;
    config.viewport = nsh_core::geometry::size(px(1100.0), px(height));
    config
}

fn headless<C: Component>(height: f32) -> Headless
where
    C::Props: Default,
{
    crate::quick::guided::fading_tables::start(config::<C>(height))
}

fn has(app: &Headless, query: &str) -> bool {
    app.screen().matches(query).unwrap()
}

#[test]
fn your_reads_shows_the_samples_the_sheet_and_what_was_set_aside() {
    let mut app = headless::<YourReads>(6000.0);
    app.wait_for_within("id:found >> text:Your reads", LIMIT)
        .unwrap();
    for words in [
        "Every sample has a read 1 and a read 2.",
        "The sample sheet names all 12 samples.",
        "12 samples, paired-end, 57.6 GB, in /data/run42",
        "It picks the reference: GENCODE 50 for human, M39 for mouse.",
        "samples.xlsx",
        "Matched all 12 samples by name. Its genotype column goes to Your samples.",
        "Undetermined_S0_R1_001.fastq.gz",
        " · the sequencer did not assign it to a sample",
        "Ready to continue",
        "WT_1_S1_R1_001.fastq.gz, WT_1_S1_R2_001.fastq.gz",
        "4.8 GB",
        "Paired",
    ] {
        assert!(has(&app, &format!("id:found >> text:{words}")), "{words}");
    }
    assert!(has(&app, "id:found >> id:reads-set-aside"));
    // Guesses wait for the person, as GEO's matching table does.
    for words in [
        "samples.xlsx names some samples a little differently. Confirm the 6 guesses below.",
        "Matching samples.xlsx to the samples found",
        "KO1 → KO_1",
        "Confirm 6 Guesses",
        "KO4, KO5 and KO6 are guesses too.",
        "Confirm the sample sheet’s 6 guesses to continue.",
        "Matched 6 of 12 by name; 6 are guesses.",
    ] {
        assert!(has(&app, &format!("id:guesses >> text:{words}")), "{words}");
    }
    // A single-end study on this Mac with no sheet, one sample unticked.
    for words in [
        "Every sample has one file: single-end reads.",
        "5 samples, single-end, 8.0 GB, in /Users/someone/Documents/fastq/pilot",
        "None. You name the groups in Your samples.",
        "Choose a Sample Sheet…",
        "Single",
    ] {
        assert!(has(&app, &format!("id:mac >> text:{words}")), "{words}");
    }
    assert!(!has(&app, "id:mac >> id:reads-set-aside"));
    // Once counting starts, the samples are fixed.
    assert!(has(
        &app,
        "id:fixed >> text:The samples are fixed after counting starts."
    ));
}

#[test]
fn the_sheet_is_matched_by_exact_names_first_then_guesses() {
    let samples = run42().samples;
    let m = match_sheet(
        &["WT_1".into(), "ko_1".into(), "KO2".into(), "Nobody".into()],
        &samples,
    );
    assert_eq!(m.exact, [("WT_1".to_string(), "WT_1".to_string())]);
    assert_eq!(
        m.guesses,
        [
            ("ko_1".to_string(), "KO_1".to_string()),
            ("KO2".to_string(), "KO_2".to_string())
        ]
    );
    assert_eq!(m.unmatched, ["Nobody"]);
}

/// An agent's suggested cores, applied, once cleared Cells loaded and the
/// kept files.
#[test]
fn suggested_cores_leave_the_other_choices() {
    let mut guide = ReadsGuide::default();
    guide.options.expected_cells = Some(3000);
    guide.options.keep_mapping = true;
    guide.options.keep_trimmed = true;
    let mut expected = guide.options.clone();
    expected.cores = Some(24);
    guide.use_cores(24);
    assert_eq!(guide.options, expected);
}

/// A plan's sheet (question 902): WT_3 was planned and didn't come, which
/// the plan's own line says, so only Nobody, in no plan, is warned about.
#[component]
fn PlannedMissing() -> impl IntoElement {
    let mut selection = run42();
    selection
        .samples
        .retain(|s| s.name == "WT_1" || s.name == "WT_2");
    let guide = |names: &[&str]| ReadsGuide {
        sheet: Some(Ok(conditions(names))),
        ..Default::default()
    };
    let only_planned = guide(&["WT_1", "WT_2", "WT_3"]);
    let with_stranger = guide(&["WT_1", "WT_2", "WT_3", "Nobody"]);
    let drawing = |id: &str, guide: &ReadsGuide| {
        let mut page = reads_page(&selection, guide, true, signal(String::new()));
        page.planned_missing = vec!["wt_3".into()];
        drawn(
            id,
            view::reads_body(&page, &reads_actions()),
            view::reads_footer(&page, &reads_actions()),
        )
    };
    view()
        .child(drawing("planned", &only_planned))
        .child(drawing("stranger", &with_stranger))
}

#[test]
fn a_planned_sample_that_didnt_come_is_no_sheet_warning() {
    assert_eq!(
        unexplained(&["WT_3".into(), "Nobody".into()], &["wt_3".into()]),
        ["Nobody"]
    );
    assert!(unexplained(&["WT_3".into()], &["WT_3".into()]).is_empty());
    let mut app = headless::<PlannedMissing>(3000.0);
    app.wait_for_within("id:planned >> text:Your reads", LIMIT)
        .unwrap();
    assert!(has(
        &app,
        "id:planned >> text:The sample sheet names all 2 samples."
    ));
    assert!(!has(
        &app,
        "id:planned >> text:No sample matches WT_3 in the sheet."
    ));
    // A sheet name no plan explains still warns, and only that one.
    assert!(has(
        &app,
        "id:stranger >> text:No sample matches Nobody in the sheet."
    ));
    assert!(!has(
        &app,
        "id:stranger >> text:No sample matches WT_3 and Nobody in the sheet."
    ));
}

// ---- Count the reads ------------------------------------------------------

fn count_page<'a>(
    guide: &'a ReadsGuide,
    mac: bool,
    finished: bool,
    cores: Signal<String>,
) -> CountPage<'a> {
    CountPage {
        cells_loaded: signal(String::new()),
        device: Device {
            label: if mac { "This Mac" } else { "lab-server" },
            mac,
        },
        organism: ReadsOrganism::Human,
        samples: if mac { 6 } else { 12 },
        paired: !mac,
        reads: guide,
        finished,
        today: "2026-11-27".into(),
        default_folder: true,
        cores,
        genes: Some(82_323),
        reads_bytes: 57_600_000_000,
        wide: false,
        way_line: false,
        pills: None,
        second: false,
        reference: None,
    }
}

fn count_drawing(id: &str, guide: &ReadsGuide, mac: bool, finished: bool) -> View {
    let cores = signal("16".to_string());
    let page = count_page(guide, mac, finished, cores);
    drawn(
        id,
        view::count_body(&page, &count_actions()),
        view::count_footer(&page, &count_actions()),
    )
}

/// Also Count the Quick Way…: the quick count's page beside the full
/// pipeline's counts in use, with the pills.
fn second_drawing(id: &str, guide: &ReadsGuide) -> View {
    let cores = signal("16".to_string());
    let mut page = count_page(guide, false, false, cores);
    page.second = true;
    page.pills = Some(Some(
        "The full pipeline is done; its table is in use.".into(),
    ));
    drawn(
        id,
        view::count_body(&page, &count_actions()),
        view::count_footer(&page, &count_actions()),
    )
}

fn server_plan() -> ReadsPlan {
    let mut p = plan(128 * GIB, 32, ReadsIndex::Full);
    p.space[0].path = "/data/projects".into();
    p.space[0].free_bytes = 2_100_000_000_000;
    p.space[0].needed_bytes = 26_500_000_000;
    p
}

fn reviewing(plan: ReadsPlan) -> ReadsGuide {
    ReadsGuide {
        plan: Some(plan),
        reviewing: true,
        ..Default::default()
    }
}

#[component]
fn Before() -> impl IntoElement {
    let mut ready = server_plan();
    ready.tools.state = ReadsToolsState::Ready;
    ready.reference.ready = true;
    ready.download_bytes = 0;
    let mut script = reviewing(server_plan());
    script.show_script = true;
    script.plan.as_mut().unwrap().script = "#!/bin/bash\n# Counts the reads.\n".into();
    let mut login = server_plan();
    login.scheduler = Some("sbatch".into());
    let mut mac8 = plan(8 * GIB, 8, ReadsIndex::Small);
    mac8.review = None;
    mac8.problems = vec![
        "This device has 8.6 GB of memory. The small index needs at least 16.0 GB of memory."
            .into(),
    ];
    let mut disk = plan(36 * GIB, 12, ReadsIndex::Full);
    disk.review = None;
    disk.space[0].free_bytes = 38_000_000_000;
    disk.space[0].enough = false;
    let mut home = server_plan();
    home.review = None;
    home.space.push(ReadsSpace {
        path: "/home/someone/.sandhill".into(),
        purposes: vec!["GENCODE reference".into()],
        free_bytes: 4_200_000_000,
        reserve_bytes: 1_000_000_000,
        needed_bytes: 23_200_000_000,
        enough: false,
    });
    home.space[0].purposes.retain(|p| p != "GENCODE reference");
    let before = ReadsGuide {
        plan: Some(server_plan()),
        ..Default::default()
    };
    let change = ReadsGuide {
        plan: Some(server_plan()),
        choices: Some(Choices {
            keep_trimmed: false,
        }),
        ..Default::default()
    };
    view()
        .child(count_drawing("before", &before, false, false))
        .child(second_drawing("second", &before))
        .child(count_drawing("change", &change, false, false))
        .child(count_drawing(
            "server",
            &reviewing(server_plan()),
            false,
            false,
        ))
        .child(count_drawing("ready", &reviewing(ready), false, false))
        .child(count_drawing("script", &script, false, false))
        .child(count_drawing(
            "mac16",
            &reviewing(plan(16 * GIB, 12, ReadsIndex::Small)),
            true,
            false,
        ))
        .child(count_drawing("mac8", &reviewing(mac8), true, false))
        .child(count_drawing("disk", &reviewing(disk), true, false))
        .child(count_drawing("home", &reviewing(home), false, false))
        .child(count_drawing("login", &reviewing(login), false, false))
}

#[test]
fn before_counting_and_the_review() {
    let mut app = headless::<Before>(12000.0);
    app.wait_for_within("id:before >> text:Count the reads", LIMIT)
        .unwrap();
    for words in [
        "On lab-server, at low priority, with 16 of its 32 cores. You can close Sandhill or this Mac: counting goes on.",
        "First, once on lab-server: the tools (sandhill-rnaseq) and the human reference (GENCODE 50), asked before anything installs or downloads.",
        "Then each sample in turn: about 3 hours for the 12, the index included.",
        "What this step makes",
        "Gene counts",
        "Gene TPM",
        "MultiQC report",
        "Run this step to continue.",
        "Change…",
        "Set Up and Count",
    ] {
        assert!(has(&app, &format!("id:before >> text:{words}")), "{words}");
    }
    // Also Count the Quick Way…, beside the full pipeline's counts.
    for words in [
        "The full pipeline is done; its table is in use.",
        "Count the same reads again, the quick way.",
        "Set Up and Count",
    ] {
        assert!(has(&app, &format!("id:second >> text:{words}")), "{words}");
    }
    assert!(has(&app, "id:second >> id:counts-pills"));
    assert!(!has(&app, "id:second >> text:Run this step to continue."));
    assert!(!has(&app, "id:before >> id:reads-review"));
    for words in [
        "Cores to use",
        "of 32 on lab-server; counting runs at low priority.",
        "Keep the trimmed reads",
        "About 57.6 GB more on lab-server. Off: each sample’s are deleted once it is counted.",
        "Apply",
        "Hide Choices",
    ] {
        assert!(has(&app, &format!("id:change >> text:{words}")), "{words}");
    }
    // The first time on a server: everything is new.
    for words in [
        "Count 12 samples on lab-server, after setting up what counting needs.",
        "Intel/AMD Linux, 32 cores: uses 16, at low priority.",
        "128 GB of memory: building the full index needs about 32 GB.",
        "2.1 TB free on /data/projects: counting needs about 26.5 GB, the reference included.",
        "sandhill-rnaseq, made by Sandhill’s micromamba in ~/.sandhill/environment; about 2.1 GB once installed:",
        "Salmon 2.12.0",
        "tximport 1.38.2, in sandhill-rnaseq’s own R; your R and its packages stay as they are.",
        "Human, GENCODE 50 (GRCh38.p14): the genome, the transcripts and the annotation, 1.2 GB from GENCODE (ftp.ebi.ac.uk), checked against GENCODE’s checksums.",
        "The full index (the whole genome as decoy): about 22.0 GB, built once in about 3 minutes.",
        r"/^\/Users\/someone\/\.sandhill\/references$/",
        "About 1.6 GB to download · 2.1 TB free · about 3 hours, the index included",
        "The script: count-reads.sh, which also runs without Sandhill.",
        "Show the Script",
    ] {
        assert!(has(&app, &format!("id:server >> text:{words}")), "{words}");
    }
    assert!(has(
        &app,
        "id:server >> id:reads-review-run >> text:Set Up and Count"
    ));
    // Everything already there: Count, and the footer's Count the Reads.
    for words in [
        "Count 12 samples on lab-server.",
        "sandhill-rnaseq: ready (Salmon 2.12.0, fastp 1.4.0, MultiQC 1.35).",
        "Human reference GENCODE 50: ready (full index), in /Users/someone/.sandhill/references.",
        "Nothing to download · 2.1 TB free · about 3 hours",
        "Count the Reads",
    ] {
        assert!(has(&app, &format!("id:ready >> text:{words}")), "{words}");
    }
    assert!(has(&app, "id:ready >> id:reads-review-run >> text:Count"));
    assert!(has(&app, "id:script >> id:reads-script"));
    assert!(has(&app, "id:script >> text:Hide the Script"));
    // A 16 GB Mac: the smaller index, said in the plan's line.
    for words in [
        "Apple silicon, 12 cores: uses 10.",
        "16 GB of memory: enough for the smaller index.",
        "This Mac has 16 GB, so Sandhill uses the smaller index. A few genes with close look-alikes can get slightly more reads.",
        "This will take about 3 hours on this Mac. Keep it plugged in.",
    ] {
        assert!(has(&app, &format!("id:mac16 >> text:{words}")), "{words}");
    }
    // Refused: the numbers, no verb, a way on, and the footer says why.
    for words in [
        "8 GB of memory.",
        "This Mac has 8 GB of memory; counting human reads needs 16 GB.",
        "Use a Server…",
    ] {
        assert!(has(&app, &format!("id:mac8 >> text:{words}")), "{words}");
    }
    assert!(!has(&app, "id:mac8 >> id:reads-review-run"));
    assert!(has(
        &app,
        "id:mac8 >> id:guided-footer >> text:This Mac has 8 GB of memory; counting human reads needs 16 GB."
    ));
    for words in [
        "This Mac has 38.0 GB free; counting needs about 27.0 GB, and Sandhill keeps 20.0 GB free.",
        "Free Up Space",
        "Use a Server…",
    ] {
        assert!(has(&app, &format!("id:disk >> text:{words}")), "{words}");
    }
    assert!(has(
        &app,
        "id:home >> text:The reference doesn’t fit in lab-server’s home folder. Change… picks a disk with more room, and lab-server remembers it."
    ));
    assert!(has(&app, "id:home >> id:reads-change-folder"));
    // A login node: the plan's line, and its tick before the verb.
    assert!(has(
        &app,
        "id:login >> text:This looks like a cluster’s login node. Most clusters don’t allow heavy work here. Sandhill can’t hand work to the scheduler yet."
    ));
    assert!(has(&app, "id:login >> text:I’m allowed to run this here"));
}

fn progress(name: &str, stage: ReadsSampleStage) -> ReadsSampleProgress {
    let done = stage == ReadsSampleStage::Done;
    ReadsSampleProgress {
        cells: None,
        name: name.into(),
        stage,
        reads: done.then_some(31_200_000),
        percent_counted: done.then_some(93.0),
        library_type: done.then(|| "ISR".into()),
        message: None,
    }
}

fn counting(stage: ReadsStage) -> ReadsRunState {
    let names: Vec<String> = run42().samples.iter().map(|s| s.name.clone()).collect();
    let mut samples: Vec<ReadsSampleProgress> = names
        .iter()
        .map(|n| progress(n, ReadsSampleStage::Waiting))
        .collect();
    for (ix, s) in samples.iter_mut().enumerate().take(4) {
        *s = progress(&names[ix], ReadsSampleStage::Done);
    }
    samples[4].stage = ReadsSampleStage::Counting;
    ReadsRunState {
        stage,
        terminal: Some("job-1".into()),
        started_at: Some(1),
        elapsed_seconds: 72 * 60,
        estimated_remaining_seconds: Some(100 * 60),
        completed_samples: 4,
        samples,
        can_continue: false,
        ..Default::default()
    }
}

fn with_state(state: ReadsRunState) -> ReadsGuide {
    let mut p = server_plan();
    p.tools.state = ReadsToolsState::NotInstalled;
    ReadsGuide {
        plan: Some(p),
        state: Some(state),
        built_on: Some("2026-11-27".into()),
        ..Default::default()
    }
}

#[component]
fn Running() -> impl IntoElement {
    let setup = with_state(ReadsRunState {
        stage: ReadsStage::InstallingTools,
        started_at: Some(1),
        terminal: Some("job-1".into()),
        samples: counting(ReadsStage::CountingSamples).samples,
        ..Default::default()
    });
    let mut download = counting(ReadsStage::DownloadingReference);
    download.transfer = Some(ReadsTransfer {
        file: "GRCh38.primary_assembly.genome.fa.gz".into(),
        bytes: 640_000_000,
        total_bytes: 1_157_912_228,
    });
    let mut index = counting(ReadsStage::BuildingIndex);
    index.elapsed_seconds = 24 * 60 + 10;
    let mut ask = with_state(counting(ReadsStage::CountingSamples));
    ask.stop_asked = true;
    let mut stopped = counting(ReadsStage::Stopped);
    stopped.samples[4].stage = ReadsSampleStage::Waiting;
    stopped.can_continue = true;
    let mut stopped = with_state(stopped);
    stopped.stopped_by_you = true;
    stopped.stopped_at = Some("WT_5".into());
    let mut continued = with_state(counting(ReadsStage::CountingSamples));
    continued.continued_from = Some(4);
    continued.state.as_mut().unwrap().elapsed_seconds = 6 * 60 + 40;
    let mut mac = counting(ReadsStage::CountingSamples);
    mac.samples.truncate(6);
    mac.samples[1..]
        .iter_mut()
        .for_each(|s| *s = progress(&s.name.clone(), ReadsSampleStage::Waiting));
    mac.samples[1].stage = ReadsSampleStage::Trimming;
    mac.completed_samples = 1;
    mac.elapsed_seconds = 31 * 60 + 4;
    mac.estimated_remaining_seconds = Some(80 * 60);
    view()
        .child(count_drawing("setup", &setup, false, false))
        .child(count_drawing(
            "download",
            &with_state(download),
            false,
            false,
        ))
        .child(count_drawing("index", &with_state(index), false, false))
        .child(count_drawing(
            "running",
            &with_state(counting(ReadsStage::CountingSamples)),
            false,
            false,
        ))
        .child(count_drawing("ask", &ask, false, false))
        .child(count_drawing("stopped", &stopped, false, false))
        .child(count_drawing("continued", &continued, false, false))
        .child(count_drawing("mac", &with_state(mac), true, false))
}

#[test]
fn counting_shows_words_and_a_row_per_sample() {
    let mut app = headless::<Running>(9000.0);
    app.wait_for_within("id:running >> text:Count the reads", LIMIT)
        .unwrap();
    for (id, words) in [
        ("setup", "Setting up: making sandhill-rnaseq"),
        (
            "setup",
            "Then the human reference: the download, then its index.",
        ),
        (
            "download",
            "Downloading the human reference: 640 MB of 1.2 GB",
        ),
        (
            "download",
            "From GENCODE (ftp.ebi.ac.uk) into /Users/someone/.sandhill/references on lab-server, then checked against GENCODE’s checksums.",
        ),
        ("download", "sandhill-rnaseq: made."),
        (
            "index",
            "Building the index (once on this server) · 24m 10s so far",
        ),
        (
            "index",
            "The full index takes about 3 minutes. Then the 12 samples.",
        ),
        (
            "index",
            "Human reference GENCODE 50: downloaded and checked.",
        ),
        (
            "running",
            "Sample 5 of 12 · counting · 1h 12m so far · about 1h 40m left",
        ),
        (
            "running",
            "Human reference GENCODE 50: ready, built today (full index).",
        ),
        ("running", "Counting the reads · 1h 12m so far"),
        ("running", "Read pairs"),
        ("running", "31.2 M"),
        ("running", "93%"),
        ("running", "Waiting"),
        ("running", "Show Log"),
        ("running", "Stop"),
        ("ask", "Stop counting?"),
        (
            "ask",
            "The 4 finished samples are kept; WT_5 is thrown away.",
        ),
        ("stopped", "Stopped. 4 of 12 samples are done."),
        (
            "stopped",
            "You stopped counting. The 4 finished samples are kept; WT_5 is counted again when you continue.",
        ),
        ("stopped", "Counting stopped: 4 of 12 samples are done."),
        ("stopped", "Continue Counting"),
        (
            "continued",
            "Sample 5 of 12 · counting · 6m 40s so far · about 1h 40m left",
        ),
        (
            "continued",
            "Continued: the 4 samples counted before were skipped.",
        ),
        (
            "mac",
            "Sample 2 of 6 · trimming · 31m 04s so far · about 1h 20m left",
        ),
        ("mac", "Trimming"),
    ] {
        assert!(
            has(&app, &format!("id:{id} >> text:{words}")),
            "{id}: {words}"
        );
    }
    // Words, rows, and a thin bar of the samples done under the top line
    // (Juanjose, 2026-12-07, Q927 C, replacing "no bar"); the footer's
    // mark turns while it counts, never the warning triangle.
    assert!(has(&app, "id:running >> id:reads-rows"));
    assert!(has(
        &app,
        "id:running >> id:reads-samples-bar >> id:progress-bar"
    ));
    assert!(!has(&app, "id:index >> id:reads-samples-bar"));
    assert!(has(&app, "id:running >> id:guided-footer >> id:spinner"));
    assert!(has(&app, "id:ask >> id:reads-stop-confirm >> text:Stop"));
    assert!(has(&app, "id:ask >> id:reads-stop-cancel >> text:Cancel"));
    assert!(!has(&app, "id:running >> id:reads-continue"));
    assert!(!has(&app, "id:stopped >> id:reads-stop"));
    // The reference is ready only once its index exists: not while the
    // tools are still being set up, before any sample or quick check
    // (d6903bcd).
    assert!(!has(
        &app,
        "id:setup >> text:Human reference GENCODE 50: ready, built today (full index)."
    ));
}

#[component]
fn Done() -> impl IntoElement {
    let mut done = counting(ReadsStage::Done);
    let reads = [
        31.2, 29.8, 33.5, 30.1, 28.4, 32.0, 34.2, 28.1, 30.4, 31.7, 29.3, 32.6,
    ];
    let shares = [
        93.0, 92.0, 94.0, 93.0, 92.0, 93.0, 94.0, 91.0, 85.0, 93.0, 92.0, 93.0,
    ];
    for (ix, s) in done.samples.iter_mut().enumerate() {
        *s = progress(&s.name.clone(), ReadsSampleStage::Done);
        s.reads = Some((reads[ix] * 1e6) as u64);
        s.percent_counted = Some(shares[ix]);
    }
    done.completed_samples = 12;
    done.elapsed_seconds = 2 * 3600 + 41 * 60;
    done.estimated_remaining_seconds = None;
    done.counts = Some("results/reads/gene_counts.tsv".into());
    let mut eleven = done.clone();
    eleven.stage = ReadsStage::Failed;
    eleven.samples[7].stage = ReadsSampleStage::Failed;
    eleven.samples[7].message = Some(
        "A compressed FASTQ file ends early or is damaged. Open the sample log for its name."
            .into(),
    );
    eleven.completed_samples = 11;
    eleven.elapsed_seconds = 2 * 3600 + 37 * 60;
    eleven.can_continue = true;
    view()
        .child(count_drawing("done", &with_state(done), false, true))
        .child(count_drawing("eleven", &with_state(eleven), false, true))
}

#[test]
fn done_hands_the_count_table_on() {
    let mut app = headless::<Done>(3000.0);
    app.wait_for_within("id:done >> text:Count the reads", LIMIT)
        .unwrap();
    for words in [
        "Counted 12 of 12 samples in 2h 41m: 28.1 to 34.2 million read pairs each, 85% to 94% of them counted.",
        "82,323",
        "2h 41m",
        "Gene counts",
        "Gene TPM",
        "Library type: paired-end, stranded (reverse), the same in every sample.",
        "The counts are Salmon’s estimates added up to genes and rounded to whole numbers; the report says so.",
        "Ready to continue",
        "Continue",
    ] {
        assert!(has(&app, &format!("id:done >> text:{words}")), "{words}");
    }
    for words in [
        "Counted 11 of 12 samples in 2h 37m. KO_2 failed.",
        "KO_2: A compressed FASTQ file ends early or is damaged. Open the sample log for its name.",
        "Continue Counting counts KO_2 again; the other 11 stay as they are.",
        "11 of 12 samples counted: KO_2 failed.",
    ] {
        assert!(has(&app, &format!("id:eleven >> text:{words}")), "{words}");
    }
    assert!(has(&app, "id:eleven >> id:reads-continue-failed"));
}

/// A FASTQ analysis whose Count the reads finished, with `input` as its
/// `counts` input and `counts` as the table the record names.
fn counted_analysis(counts: Option<&str>, input: &str) -> sandhill_proto::GuidedAnalysis {
    use sandhill_proto::{
        GuidedAnalysis, GuidedInput, GuidedInputRole, GuidedKind, GuidedLanguage, GuidedReads,
        GuidedStatus, GuidedStepId,
    };
    let mut analysis = GuidedAnalysis {
        figure_colours: None,
        version: 1,
        kind: GuidedKind::BulkRnaseq,
        language: GuidedLanguage::R,
        name: "Reads".into(),
        inputs: vec![GuidedInput {
            role: GuidedInputRole::Counts,
            file: input.into(),
            source: input.into(),
            bytes: Some(1),
            sha256: String::new(),
            downloaded: None,
            sample: None,
        }],
        reads: Some(GuidedReads {
            selection: run42(),
            reference: None,
            tools: Vec::new(),
            counts: counts.map(str::to_owned),
            pipeline: None,
            compare_in_report: false,
            fastq_checksum_issues: Default::default(),
            atac: None,
            counted_in: None,
            made: Vec::new(),
        }),
        imaging: None,
        qpcr: None,
        blots: None,
        geo_symbol_package: None,
        steps: Vec::new(),
        report_file: None,
        report_sha256: None,
        design: None,
    };
    analysis.add_missing_steps();
    for step in &mut analysis.steps {
        if step.id == GuidedStepId::CountReads {
            step.status = GuidedStatus::Done;
        }
    }
    analysis
}

#[test]
fn a_full_pipeline_count_opens_the_steps_after_it() {
    use sandhill_proto::{GuidedStepId, PIPELINE_COUNTS, READS_COUNTS};
    let quick = counted_analysis(None, READS_COUNTS);
    assert!(super::counted(&quick));
    let pipeline = counted_analysis(Some(PIPELINE_COUNTS), PIPELINE_COUNTS);
    assert!(super::counted(&pipeline));
    assert!(!super::waits_for_counts(&pipeline, GuidedStepId::Samples));
    // The record names the pipeline's table, which isn't an input yet.
    let waiting = counted_analysis(Some(PIPELINE_COUNTS), READS_COUNTS);
    assert!(!super::counted(&waiting));
    assert!(super::waits_for_counts(&waiting, GuidedStepId::Samples));
}

#[component]
fn SingleCellPages() -> impl IntoElement {
    use sandhill_proto::{
        ReadsCheckStage, ReadsFailure, ReadsFailureKind, ReadsKit, ReadsQuickCheck,
    };
    let mut review = reviewing(plan(64 * GIB, 16, ReadsIndex::SingleCell));
    review.single_cell = true;
    let mut selection = run42();
    selection.samples[0].sample_name = Some("Mouse_1".into());
    selection.samples[1].sample_name = Some("Mouse_1".into());
    let plan = review.plan.as_mut().unwrap();
    plan.tools.packages.push(sandhill_proto::PlannedPackage {
        name: "simpleaf".into(),
        source: "bioconda".into(),
        spec: "simpleaf=0.31.0".into(),
        version: Some("0.31.0".into()),
    });
    plan.barcode_lists.push(sandhill_proto::ReadsBarcodeList {
        kit: ReadsKit::TenxV3,
        name: "3M-february-2018".into(),
        url: String::new(),
        sha256: String::new(),
        bytes: 115_512_960,
        ready: false,
    });
    review.choices = Some(Choices::default());
    let checking = ReadsGuide {
        single_cell: true,
        state: Some(ReadsRunState {
            stage: ReadsStage::Stopped,
            quick_check: ReadsQuickCheck {
                stage: ReadsCheckStage::Paused,
                problems: vec![ReadsFailure {
                    kind: ReadsFailureKind::Kit,
                    sample: Some("WT_1".into()),
                    file: None,
                    message: "More than one 10x kit fits WT_1’s reads.".into(),
                    advice: "Choose the kit from the sequencing facility’s sample sheet.".into(),
                    actions: vec![
                        sandhill_proto::ReadsAction::ChooseKit,
                        sandhill_proto::ReadsAction::LeaveOut,
                    ],
                }],
                ..Default::default()
            },
            ..Default::default()
        }),
        ..Default::default()
    };
    let finding = ReadsGuide {
        single_cell: true,
        state: Some(ReadsRunState {
            stage: ReadsStage::CountingSamples,
            completed_samples: 0,
            samples: vec![progress("WT_1", ReadsSampleStage::FindingCells)],
            elapsed_seconds: 45,
            ..Default::default()
        }),
        ..Default::default()
    };
    let failed = ReadsGuide {
        single_cell: true,
        state: Some(ReadsRunState {
            stage: ReadsStage::Failed,
            failures: vec![ReadsFailure {
                kind: ReadsFailureKind::BarcodeDownload,
                sample: None,
                file: None,
                message: "Couldn’t get the barcode list.".into(),
                advice: "Try the download again.".into(),
                actions: vec![sandhill_proto::ReadsAction::DownloadAndSend],
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let sent = ReadsGuide {
        reference_transfer: Some(super::reference_send::Transfer::Ready),
        ..failed.clone()
    };
    view()
        .child(reads_drawing("cell-reads", &selection, &review, true))
        .child(count_drawing("cell-review", &review, true, false))
        .child(count_drawing("cell-kit", &checking, true, false))
        .child(count_drawing("cell-finding", &finding, true, false))
        .child(count_drawing("cell-offline", &failed, false, false))
        .child(count_drawing("cell-files-sent", &sent, false, false))
}

#[test]
fn single_cell_review_kit_question_and_finding_cells_use_the_reads_pages() {
    let mut app = headless::<SingleCellPages>(5000.0);
    app.wait_for_within("id:cell-review >> text:10x barcode lists", LIMIT)
        .unwrap();
    assert!(has(&app, "id:cell-review >> text:Keep the mapping files"));
    assert!(has(&app, "id:cell-review >> text:Cells loaded"));
    assert!(has(
        &app,
        "id:cell-kit >> text:More than one 10x kit fits WT_1’s reads."
    ));
    assert!(has(&app, "id:cell-kit >> text:10x 3′ v4"));
    assert!(has(&app, "id:cell-kit >> text:10x 5′ v1 / v2"));
    assert!(has(&app, "id:cell-kit >> text:10x 5′ v3"));
    assert!(has(&app, "id:cell-reads >> id:reads-row-0 >> text:Mouse_1"));
    assert!(has(&app, "id:cell-reads >> id:reads-row-1 >> text:Mouse_1"));
    assert!(has(&app, "id:cell-reads >> id:reads-organism-other"));
    assert!(has(&app, "id:cell-review >> id:reads-change-folder"));
    assert!(has(
        &app,
        "id:cell-finding >> text:Library 1 of 1 · finding cells · 45s so far"
    ));
    assert!(has(
        &app,
        "id:cell-offline >> text:Download on This Mac and Send"
    ));
    assert!(has(
        &app,
        "id:cell-files-sent >> text:lab-server checked the files against their pinned checksums. Continue Counting uses them."
    ));
}

#[test]
fn the_single_cell_review_names_an_ensembl_or_custom_reference() {
    let mut plan = plan(32 * GIB, 8, ReadsIndex::SingleCell);
    plan.reference.ready = false;
    plan.reference.reference.organism = ReadsOrganism::Other;
    plan.reference.reference.origin = sandhill_proto::ReadsReferenceOrigin::Ensembl {
        species: "danio_rerio".into(),
        name: "Zebrafish".into(),
    };
    plan.reference.reference.release = "116".into();
    plan.reference.reference.genome = "GRCz11".into();
    assert!(
        words::reference_lines(&plan, None)[0]
            .starts_with("Zebrafish, Ensembl 116 (GRCz11) · Genome and annotation from Ensembl")
    );
    plan.reference.reference.origin = sandhill_proto::ReadsReferenceOrigin::Files {
        name: "My assembly".into(),
        fingerprint: "a".repeat(64),
    };
    plan.reference.copy_bytes = 2_000_000;
    assert!(
        words::reference_lines(&plan, None)[0]
            .starts_with("My assembly · Your files · 2.0 MB to copy into the reference folder.")
    );
}

#[test]
fn a_conditions_sheet_assigns_the_sample_once_for_two_libraries() {
    let mut selection = run42();
    for row in &mut selection.samples[..2] {
        row.sample_name = Some("Mouse_1".into());
    }
    let exact = match_sheet(&["Mouse_1".into(), "WT_1".into()], &selection.samples);
    assert_eq!(exact.exact, [("Mouse_1".into(), "Mouse_1".into())]);
    assert_eq!(exact.unmatched, ["WT_1"]);
    let former = match_sheet(&["WT_2".into()], &selection.samples);
    assert_eq!(former.guesses, [("WT_2".into(), "Mouse_1".into())]);
}

#[test]
fn single_cell_memory_review_distinguishes_counting_from_building() {
    let device = Device {
        label: "This Mac",
        mac: true,
    };
    for gib in [8, 16, 32, 64] {
        for (ready, need) in [(true, 8), (false, 16)] {
            let mut p = plan(gib * GIB, 8, ReadsIndex::SingleCell);
            p.reference.ready = ready;
            p.minimum_memory_bytes = need * GIB;
            if gib < need {
                p.review = None;
            }
            assert_eq!(!words::refusals(&device, &p, true).is_empty(), gib < need);
            assert!(words::small_index_line(&device, &p).is_none());
        }
    }
}

/// FASTQ phase 2: the quick check, the failures and Clean Up.
mod phase2;

/// FASTQ phase 3: other organisms, your own files, sending a reference.
mod phase3;

/// Several experiments in one reads folder, phase 1: the Experiment
/// column, its words and Read quality's groups.
mod experiments;

/// Files named `_1` and `_2` whose ends differ, in Bulk RNA-seq's Your
/// reads (Q1172): said, with Read as Two Samples.
#[component]
fn EndsDiffer() -> impl IntoElement {
    let selection = run42();
    let first = selection.samples[0].name.clone();
    let guide = ReadsGuide {
        ends_differ: vec![(
            first.clone(),
            format!(
                "{first}’s files may be two samples, not the two ends of the same reads: {first}_1.fastq.gz’s reads are 50 bases long and {first}_2.fastq.gz’s 100. The two ends of the same reads are as long and as many."
            ),
        )],
        ..Default::default()
    };
    reads_drawing("ends", &selection, &guide, false)
}

#[test]
fn bulk_rnaseq_offers_to_read_differing_ends_as_two_samples() {
    let mut app = headless::<EndsDiffer>(3000.0);
    app.wait_for_within("id:ends >> text:Your reads", LIMIT)
        .unwrap();
    assert!(has(
        &app,
        "id:ends >> text:If they are the two ends of the same reads, leave them as they are."
    ));
    app.press("id:ends >> id:reads-two-samples").unwrap();
}

/// Juanjose, 2026-12-16: the samples' tables copy with their column names
/// and a cell under each, the ticks too.
#[test]
fn the_tables_copy_a_cell_under_each_column_name() {
    use crate::quick::guided::copying::whole_table;
    let mut app = headless::<YourReads>(6000.0);
    app.wait_for_within("id:found >> id:reads-row-0", LIMIT)
        .unwrap();
    let reads = whole_table(&mut app, "id:found >> id:reads-row-0");
    assert_eq!(
        reads[..2],
        [
            "Count | Sample | Reads | Files | Size",
            "Yes | WT_1 | Paired | WT_1_S1_R1_001.fastq.gz, WT_1_S1_R2_001.fastq.gz | 4.8 GB"
        ]
    );
    let mut app = headless::<Running>(9000.0);
    app.wait_for_within("id:running >> id:reads-rows", LIMIT)
        .unwrap();
    let running = whole_table(&mut app, "id:running >> id:reads-rows");
    assert_eq!(
        running[..2],
        [
            "Sample | State | Read pairs | Counted",
            "WT_1 | Done | 31.2 M | 93%"
        ]
    );
    assert_eq!(running[5], "WT_5 | Counting |  | ");
}

#[component]
fn NarrowReads() -> impl IntoElement {
    let selection = run42();
    let guide = ReadsGuide::default();
    let page = reads_page(&selection, &guide, true, signal(String::new()));
    view()
        .w(px(600.0))
        .child(view::reads_body(&page, &reads_actions()))
}

#[test]
fn bulks_reads_scroll_on_a_narrow_page() {
    let mut app = headless::<NarrowReads>(3000.0);
    goes_on(&mut app, "id:reads-row-0");
}

#[component]
fn NarrowCells() -> impl IntoElement {
    let mut review = reviewing(plan(64 * GIB, 16, ReadsIndex::SingleCell));
    review.single_cell = true;
    let selection = run42();
    let page = reads_page(&selection, &review, true, signal(String::new()));
    view()
        .w(px(480.0))
        .child(view::reads_body(&page, &reads_actions()))
}

#[test]
fn single_cells_reads_scroll_on_a_narrow_page() {
    let mut app = headless::<NarrowCells>(3000.0);
    goes_on(&mut app, "id:reads-row-0");
}

pub(super) fn cell_metrics() -> sandhill_proto::ReadsCellMetrics {
    sandhill_proto::ReadsCellMetrics {
        kit: sandhill_proto::ReadsKit::TenxV3,
        called: 12_345,
        median_genes: Some(3_210.0),
        median_molecules: Some(11_870.0),
        mean_reads: Some(48_020.0),
        percent_valid_barcodes: 96.4,
        percent_reads_in_cells: Some(88.8),
        percent_saturation: Some(54.4),
        clear_cliff: true,
    }
}

/// The samples' tables with long names, one experiment's name longer still.
#[component]
fn LongNames() -> impl IntoElement {
    use crate::quick::guided::whole_tables::LONG;
    let mut bulk = run42();
    bulk.samples.truncate(2);
    for (row, name) in bulk.samples.iter_mut().zip(LONG) {
        *row = sample(name, true);
        row.experiment = Some("LNCaP shTP53 with R1881 for 24 hours".into());
    }
    let mut cells = bulk.clone();
    for row in &mut cells.samples {
        row.experiment = None;
        row.sample_name = Some("Patient_12_tumour_core_left_lobe".into());
        row.kit = Some(sandhill_proto::ReadsKit::TenxV3);
        row.lanes = vec![row.lanes[0].clone(); 8];
    }
    let several = ReadsGuide {
        experiments_from: Some(sandhill_proto::ExperimentsFrom::Folders),
        ..Default::default()
    };
    let mut library = reviewing(plan(64 * GIB, 16, ReadsIndex::SingleCell));
    library.single_cell = true;
    let counted = |single_cell: bool| {
        let mut state = counting(ReadsStage::CountingSamples);
        state.samples.truncate(2);
        for (row, name) in state.samples.iter_mut().zip(LONG) {
            row.name = name.into();
            row.cells = single_cell.then(cell_metrics);
        }
        state.samples[1].stage = ReadsSampleStage::FindingCells;
        ReadsGuide {
            single_cell,
            ..with_state(state)
        }
    };
    view()
        .child(reads_drawing("bulk", &bulk, &several, false))
        .child(reads_drawing("cells", &cells, &library, false))
        .child(count_drawing("counting", &counted(false), false, false))
        .child(count_drawing("finding", &counted(true), false, false))
}

#[test]
fn the_samples_tables_cut_nothing_at_any_size() {
    crate::quick::guided::whole_tables::nothing_cut(
        &[
            "id:bulk >> id:reads-table",
            "id:cells >> id:reads-table",
            "id:counting >> id:reads-rows",
            "id:finding >> id:reads-rows",
        ],
        || config::<LongNames>(6000.0),
    );
}
