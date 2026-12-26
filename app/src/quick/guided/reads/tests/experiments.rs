//! Several experiments in one reads folder, phase 1, without a window
//! (`docs/design/experiment-groups-plan.md`, sections 3.1 and 9): Your
//! reads' Experiment column with its menus, the summary and the line
//! under it, the quiet Several Experiments… and One Experiment, and Read
//! quality's rows grouped by experiment.

use super::*;
use sandhill_proto::{
    ExperimentsFrom, ReadsQuality, ReadsQualitySample, ReadsRoute, experiments_in,
};

use super::super::quality::{self, QualityActions, QualityPage};

/// The drawings' run: LNCaP DHT and MCF7 siTP53 in their sub-folders,
/// two more samples in none.
fn run() -> ReadsSelection {
    let in_folder = |name: &str, folder: &str, experiment: Option<&str>| {
        let mut row = sample(name, true);
        for lane in &mut row.lanes {
            for file in [Some(&mut lane.read1), lane.read2.as_mut()]
                .into_iter()
                .flatten()
            {
                file.path = file
                    .path
                    .replace("/data/run42", &format!("/data/run-2026-12-15/{folder}"));
            }
        }
        row.experiment = experiment.map(str::to_owned);
        row
    };
    let mut samples = Vec::new();
    for name in ["veh_1", "veh_2", "DHT_1", "DHT_2"] {
        samples.push(in_folder(name, "LNCaP_DHT", Some("LNCaP DHT")));
    }
    for name in ["siNT_1", "siNT_2", "siTP53_1", "siTP53_2"] {
        samples.push(in_folder(name, "MCF7_siTP53", Some("MCF7 siTP53")));
    }
    for name in ["spare_1", "spare_2"] {
        samples.push(in_folder(name, "other", None));
    }
    ReadsSelection {
        organism: ReadsOrganism::Human,
        reference: None,
        samples,
        sample_sheet: None,
    }
}

#[component]
fn Experiments() -> impl IntoElement {
    let several = run();
    let guessed = ReadsGuide {
        experiments_from: Some(ExperimentsFrom::Folders),
        ..Default::default()
    };
    // One experiment: no column, the quiet button under the table.
    let mut one = several.clone();
    for row in &mut one.samples {
        row.experiment = None;
    }
    // Several Experiments… pressed: the column, every sample in none.
    let opened = ReadsGuide {
        experiments_open: true,
        ..Default::default()
    };
    // New Experiment… typed in the first row.
    let naming = ReadsGuide {
        naming_experiment: Some(0),
        ..Default::default()
    };
    // Counting started: the samples, and their experiments, are fixed.
    let fixed = ReadsGuide {
        state: Some(ReadsRunState {
            stage: ReadsStage::CountingSamples,
            started_at: Some(1),
            ..Default::default()
        }),
        ..Default::default()
    };
    let plan = {
        let rename = signal(String::new());
        let mut page = reads_page(&several, &guessed, false, rename);
        page.experiments = false;
        drawn(
            "plan",
            view::reads_body(&page, &reads_actions()),
            view::reads_footer(&page, &reads_actions()),
        )
    };
    view()
        .child(reads_drawing("several", &several, &guessed, false))
        .child(reads_drawing("one", &one, &ReadsGuide::default(), false))
        .child(reads_drawing("opened", &one, &opened, false))
        .child(reads_drawing("naming", &several, &naming, false))
        .child(reads_drawing("fixed", &several, &fixed, false))
        .child(plan)
}

#[test]
fn your_reads_shows_each_samples_experiment_and_the_way_to_change_it() {
    let mut app = headless::<Experiments>(9000.0);
    app.wait_for_within("id:several >> text:Your reads", LIMIT)
        .unwrap();
    for words in [
        "10 samples in 2 experiments, paired-end, 48.0 GB, in /data/run-2026-12-15",
        "Experiments from the sub-folders: LNCaP DHT (4 samples), MCF7 siTP53 (4); 2 samples in none. They are counted together here, and each is analysed on its own afterwards.",
        "Experiment",
        "LNCaP DHT",
        "MCF7 siTP53",
        "Not in an experiment",
        "One Experiment",
    ] {
        assert!(
            has(&app, &format!("id:several >> {}", text_contains(words))),
            "{words}"
        );
    }
    assert!(has(&app, "id:several >> id:reads-experiment-0"));
    assert!(has(&app, "id:several >> id:reads-experiment-9"));
    // One experiment: as before, with only the quiet button.
    assert!(has(
        &app,
        "id:one >> text:10 samples, paired-end, 48.0 GB, in /data/run-2026-12-15"
    ));
    assert!(has(&app, "id:one >> text:Several Experiments…"));
    assert!(!has(&app, "id:one >> id:reads-experiment-0"));
    assert!(!has(&app, "id:one >> id:reads-experiments-line"));
    // Several Experiments… opens the column before any sample has one.
    assert!(has(&app, "id:opened >> id:reads-experiment-0"));
    assert!(has(&app, "id:opened >> text:One Experiment"));
    // New Experiment…'s name is typed in the row's cell.
    assert!(has(&app, "id:naming >> id:reads-experiment-field"));
    // Once counting has started the experiments are fixed: no button, and
    // the menus don't open (Move to… is the Experiments step's).
    assert!(!has(&app, "id:fixed >> id:reads-experiments-button"));
    assert!(has(&app, "id:fixed >> id:reads-experiment-0"));
    // A plan, ATAC-seq or single-cell: no experiments at all.
    assert!(!has(&app, "id:plan >> id:reads-experiment-0"));
    assert!(!has(&app, "id:plan >> id:reads-experiments-button"));
    assert!(!has(&app, "id:plan >> id:reads-experiments-line"));
}

#[test]
fn the_words_count_the_experiments_and_say_where_they_came_from() {
    let selection = run();
    assert_eq!(
        experiments_in(&selection.samples),
        ["LNCaP DHT", "MCF7 siTP53"]
    );
    let line = |from| words::experiments_line(&selection.samples, from).unwrap();
    assert!(line(Some(ExperimentsFrom::Sheet)).starts_with("Experiments from the sample sheet: "));
    assert!(line(Some(ExperimentsFrom::Names)).starts_with("Experiments from the names: "));
    assert!(
        line(None)
            .starts_with("Experiments: LNCaP DHT (4 samples), MCF7 siTP53 (4); 2 samples in none.")
    );
    // A sample left out isn't counted in its experiment.
    let mut left_out = selection.clone();
    left_out.samples[0].included = false;
    assert!(
        words::experiments_line(&left_out.samples, None)
            .unwrap()
            .starts_with("Experiments: LNCaP DHT (3 samples), MCF7 siTP53 (4);")
    );
    // One experiment: no line, and the summary as before.
    let mut one = selection.clone();
    for row in &mut one.samples {
        row.experiment = Some("LNCaP DHT".into());
    }
    assert_eq!(words::experiments_line(&one.samples, None), None);
    assert!(!words::summary(&one.samples, "/data").contains("experiment"));
}

fn quality_row(sample: &str) -> ReadsQualitySample {
    ReadsQualitySample {
        sample: sample.into(),
        paired: true,
        reads: Some(30_000_000),
        kept: Some(29_000_000),
        counted: Some(25_000_000),
        percent_kept: Some(96.7),
        percent_counted: Some(86.2),
        library_type: Some("ISR".into()),
        ..ReadsQualitySample::default()
    }
}

#[component]
fn GroupedQuality() -> impl IntoElement {
    let measured: &'static ReadsQuality = Box::leak(Box::new(ReadsQuality {
        route: ReadsRoute::Quick,
        summary: "5 samples in 2 experiments.".into(),
        samples: ["siNT_1", "veh_1", "spare_1", "DHT_1", "siTP53_1"]
            .into_iter()
            .map(quality_row)
            .collect(),
        median_reads: Some(30_000_000.),
        median_percent_counted: Some(86.2),
        warning_count: 0,
        checks: Vec::new(),
        table: "results/reads/read_quality.tsv".into(),
        figures: Vec::new(),
        figure_notes: Vec::new(),
        multiqc_report: None,
    }));
    let page = QualityPage {
        route: ReadsRoute::Quick,
        quality: Some(measured),
        figures: Vec::new(),
        pills: None,
        also_run: false,
        also_count: false,
        compare: None,
        leave_out: None,
        left_out: Vec::new(),
        library_samples: Default::default(),
        wide: false,
        experiments: vec![
            ("LNCaP DHT".into(), vec!["veh_1".into(), "DHT_1".into()]),
            (
                "MCF7 siTP53".into(),
                vec!["siNT_1".into(), "siTP53_1".into()],
            ),
        ],
        run_samples: None,
    };
    let nothing: view::Act = Rc::new(|| {});
    let actions = QualityActions {
        way: Rc::new(|_| {}),
        open_report: nothing.clone(),
        also_run: nothing.clone(),
        also_count: nothing.clone(),
        leave_out: Rc::new(|_| {}),
        next: nothing,
    };
    view()
        .w(px(1000.0))
        .test_id("grouped")
        .child(quality::body(page, &actions))
}

#[test]
fn read_quality_groups_the_rows_under_each_experiment() {
    let mut app = headless::<GroupedQuality>(3000.0);
    app.wait_for_within("id:grouped >> text:Read quality", LIMIT)
        .unwrap();
    // Each experiment's name above its samples, in the run's order;
    // samples in no experiment last.
    let order: Vec<String> = [
        "quality-experiment-0",
        "quality-row-0",
        "quality-row-1",
        "quality-experiment-2",
        "quality-row-2",
        "quality-row-3",
        "quality-experiment-4",
        "quality-row-4",
    ]
    .iter()
    .map(|id| format!("id:grouped >> id:{id}"))
    .collect();
    for query in &order {
        assert!(has(&app, query), "{query}");
    }
    for (id, words) in [
        ("quality-experiment-0", "LNCaP DHT"),
        ("quality-row-0", "veh_1"),
        ("quality-row-1", "DHT_1"),
        ("quality-experiment-2", "MCF7 siTP53"),
        ("quality-row-2", "siNT_1"),
        ("quality-row-3", "siTP53_1"),
        ("quality-experiment-4", "In no experiment"),
        ("quality-row-4", "spare_1"),
    ] {
        assert!(
            has(&app, &format!("id:grouped >> id:{id} >> text:{words}")),
            "{id}: {words}"
        );
    }
}

// ---- Phase 2: the run's Experiments step, and an experiment's analysis ----

use super::super::experiments::{
    self as step, ExperimentsActions, ExperimentsPage, counted_body, counted_words,
};
use sandhill_proto::{CountedIn, ExperimentUnlike, ReadsExperiment, ReadsExperiments};

/// The drawings' run after counting: three experiments, and two samples
/// in none.
fn counted_run() -> ReadsExperiments {
    let experiment = |name: &str, samples: &[&str]| ReadsExperiment {
        name: name.into(),
        samples: samples.iter().map(|s| s.to_string()).collect(),
        plan_samples: Vec::new(),
        added_up: true,
        analysis: None,
        analysis_missing: false,
        folder_name: name.into(),
        groups: Some(2),
    };
    ReadsExperiments {
        experiments: vec![
            experiment("LNCaP DHT", &["veh_1", "veh_2", "DHT_1", "DHT_2"]),
            experiment("MCF7 siTP53", &["siNT_1", "siNT_2", "siTP53_1", "siTP53_2"]),
            experiment("HUVEC hypoxia", &["normoxia_1", "hypoxia_1"]),
        ],
        outside: Vec::new(),
        compared: true,
        unlike: Vec::new(),
        parent: "/data/Analyses".into(),
    }
}

fn made(mut state: ReadsExperiments, which: &[usize]) -> ReadsExperiments {
    for &ix in which {
        let e = &mut state.experiments[ix];
        e.analysis = Some(format!("/data/Analyses/{}", e.name));
    }
    state
}

fn experiments_actions() -> ExperimentsActions {
    ExperimentsActions {
        make: Rc::new(|_| {}),
        open: Rc::new(|_| {}),
        menu: Rc::new(|_| {}),
        named: Rc::new(|| {}),
        cancel: Rc::new(|| {}),
        into_plan: Rc::new(|_| {}),
        choose_plan: Rc::new(|_| {}),
        confirm_plan: Rc::new(|| {}),
        close_plan: Rc::new(|| {}),
        toggle_similarity: Rc::new(|| {}),
        similarity_page: Rc::new(|_, _| {}),
    }
}

/// One state of the step: its page and footer under an id.
fn step_drawing(
    id: &str,
    state: Option<ReadsExperiments>,
    counted: bool,
    change: impl FnOnce(&mut ExperimentsPage),
) -> View {
    let state: &'static Option<Result<ReadsExperiments, String>> =
        Box::leak(Box::new(state.map(Ok)));
    let mut page = ExperimentsPage {
        state: state.as_ref(),
        counted,
        sending: false,
        error: None,
        renaming: None,
        naming_for: None,
        text: signal(String::new()),
        plan: None,
        similarity: None,
    };
    change(&mut page);
    drawn(
        id,
        step::body(&page, &experiments_actions()),
        step::footer(&page, &experiments_actions()),
    )
}

#[component]
fn ExperimentsStep() -> impl IntoElement {
    let run = counted_run();
    // DHT_2's counts are most like MCF7's; two samples in no experiment;
    // HUVEC hypoxia with one group.
    let mut doubtful = run.clone();
    doubtful.unlike = vec![ExperimentUnlike {
        sample: "DHT_2".into(),
        experiment: Some("LNCaP DHT".into()),
        like: "MCF7 siTP53".into(),
    }];
    doubtful.outside = vec!["spare_1".into(), "spare_2".into()];
    doubtful.experiments[2].groups = Some(1);
    let all_made = made(run.clone(), &[0, 1, 2]);
    let mut deleted = all_made.clone();
    deleted.experiments[1].analysis_missing = true;
    let mut late = made(run.clone(), &[0, 1]);
    late.experiments[2].name = "Spare".into();
    view()
        .child(step_drawing("before", Some(run.clone()), false, |_| {}))
        .child(step_drawing("ready", Some(run.clone()), true, |_| {}))
        .child(step_drawing(
            "doubtful",
            Some(doubtful.clone()),
            true,
            |_| {},
        ))
        .child(step_drawing("made", Some(all_made), true, |_| {}))
        .child(step_drawing("deleted", Some(deleted), true, |_| {}))
        .child(step_drawing("late", Some(late), true, |_| {}))
        .child(step_drawing("renaming", Some(run.clone()), true, |p| {
            p.renaming = Some("HUVEC hypoxia");
        }))
        .child(step_drawing("naming", Some(doubtful), true, |p| {
            p.naming_for = Some("spare_1");
        }))
        .child(step_drawing("sending", Some(run.clone()), true, |p| {
            p.sending = true;
        }))
        .child(step_drawing("failed", Some(run), true, |p| {
            p.error = Some("The run is counting. Move samples once it ends.");
        }))
        .child(step_drawing("reading", None, true, |_| {}))
}

#[test]
fn the_experiments_step_lists_each_experiment_and_makes_their_analyses() {
    let mut app = headless::<ExperimentsStep>(12000.0);
    app.wait_for_within("id:ready >> text:Experiments", LIMIT)
        .unwrap();
    let says = |app: &Headless, id: &str, words: &str| {
        has(app, &format!("id:{id} >> {}", text_contains(words)))
    };
    // Before counting: the experiments, nothing to make yet.
    assert!(says(&app, "before", "LNCaP DHT"));
    assert!(says(&app, "before", "After counting"));
    assert!(says(
        &app,
        "before",
        "Each experiment’s analysis is made once counting ends."
    ));
    assert!(!has(&app, "id:before >> id:experiments-make"));
    assert!(!has(&app, "id:before >> id:experiments-alike"));
    // After counting: the two lines, each experiment's samples and where
    // its analysis goes, and Make the 3 Analyses.
    for words in [
        "Each sample’s counts are most like the other samples of its experiment.",
        "Every counted sample is in an experiment.",
        "veh_1, veh_2, DHT_1, DHT_2",
        "Into the Plan…",
        "Experiments that share their controls belong together.",
        "10 samples counted, in 3 experiments.",
        "Make the 3 Analyses",
    ] {
        assert!(says(&app, "ready", words), "{words}");
    }
    assert!(has(&app, "id:ready >> id:experiment-into-plan-0"));
    assert!(has(&app, "id:ready >> id:experiment-similarity-toggle"));
    assert!(!has(&app, "id:ready >> id:experiment-similarity-grid"));
    assert!(!has(&app, "id:before >> id:experiment-into-plan-0"));
    // A sample like another experiment's, samples in none, one group.
    for words in [
        "DHT_2’s counts are most like MCF7 siTP53’s samples, not LNCaP DHT’s: it may be in the wrong experiment. LNCaP DHT’s arrow moves it.",
        "2 samples are in no experiment: spare_1, spare_2. They are counted in this run and go in no analysis.",
        "HUVEC hypoxia has one group: Find changed genes needs two.",
        "In no experiment",
        "12 samples counted, in 3 experiments.",
    ] {
        assert!(says(&app, "doubtful", words), "{words}");
    }
    assert!(!has(&app, "id:doubtful >> id:experiments-alike"));
    assert!(has(&app, "id:doubtful >> id:experiments-row-outside"));
    // Made: each row opens its analysis; the footer says so.
    assert!(has(&app, "id:made >> id:experiments-open-0"));
    assert!(has(&app, "id:made >> id:experiments-open-2"));
    assert!(says(&app, "made", "3 analyses ready."));
    assert!(!has(&app, "id:made >> id:experiment-into-plan-0"));
    assert!(!has(&app, "id:made >> id:experiments-make"));
    // One deleted: Make Again in its row, and in the footer.
    assert!(says(&app, "deleted", "Deleted"));
    assert!(has(&app, "id:deleted >> id:experiments-again-1"));
    assert!(says(&app, "deleted", "Make the Analysis"));
    // An experiment added after the others were made: Make Analysis in
    // its row.
    assert!(has(&app, "id:late >> id:experiments-make-2"));
    // Rename… and New Experiment… are typed in the experiment's row.
    assert!(has(&app, "id:renaming >> id:experiments-name-field"));
    assert!(!has(&app, "id:renaming >> id:experiments-name-2"));
    assert!(has(&app, "id:naming >> id:experiments-name-field"));
    assert!(!has(&app, "id:naming >> id:experiments-name-outside"));
    // Making, an error, and before the facts are read.
    assert!(says(&app, "sending", "Making the analyses…"));
    assert!(says(
        &app,
        "failed",
        "The run is counting. Move samples once it ends."
    ));
    assert!(says(&app, "reading", "Reading the experiments…"));
}

#[test]
fn only_what_is_left_is_made() {
    let run = counted_run();
    assert_eq!(step::to_make(&run).len(), 3);
    let mut some = made(run.clone(), &[0, 2]);
    assert_eq!(step::to_make(&some), ["MCF7 siTP53"]);
    // A deleted analysis is made again; an experiment with no counted
    // samples isn't made.
    some.experiments[0].analysis_missing = true;
    some.experiments[1].samples.clear();
    assert_eq!(step::to_make(&some), ["LNCaP DHT"]);
    // A change in the run reaches the analyses that are there, open in
    // another tab under either spelling of their folder.
    assert_eq!(step::made_folders(&some), ["/data/Analyses/HUVEC hypoxia"]);
    assert!(step::same_folder(
        "/data/Analyses/HUVEC hypoxia",
        "/data/Analyses/HUVEC hypoxia/"
    ));
    assert!(!step::same_folder(
        "/data/Analyses/HUVEC hypoxia",
        "/data/Analyses/HUVEC"
    ));
}

fn lncap() -> CountedIn {
    CountedIn {
        run: "/data/Analyses/Run 2026-12-15".into(),
        run_name: "Run 2026-12-15".into(),
        experiment: "LNCaP DHT".into(),
        other_samples: 6,
        other_experiments: 2,
        run_names: Default::default(),
    }
}

#[component]
fn MadeAnalysis() -> impl IntoElement {
    let counted: &'static ReadsRunState = Box::leak(Box::new(ReadsRunState {
        stage: ReadsStage::Done,
        samples: ["veh_1", "DHT_1"]
            .into_iter()
            .map(|name| ReadsSampleProgress {
                name: name.into(),
                stage: ReadsSampleStage::Done,
                reads: Some(31_400_000),
                percent_counted: Some(88.4),
                library_type: Some("ISR".into()),
                message: None,
                cells: None,
            })
            .collect(),
        counted_in: Some("Run 2026-12-15".into()),
        run_folder: Some("/data/Analyses/Run 2026-12-15".into()),
        ..Default::default()
    }));
    let pipeline: &'static ReadsRunState = Box::leak(Box::new(ReadsRunState {
        counts: Some(sandhill_proto::PIPELINE_COUNTS.into()),
        ..counted.clone()
    }));
    let open: view::Act = Rc::new(|| {});
    // Its Read quality: its own rows, and the run's report.
    let measured: &'static ReadsQuality = Box::leak(Box::new(ReadsQuality {
        route: ReadsRoute::Quick,
        summary: "2 samples.".into(),
        samples: ["veh_1", "DHT_1"].into_iter().map(quality_row).collect(),
        median_reads: Some(30_000_000.),
        median_percent_counted: Some(86.2),
        warning_count: 0,
        checks: Vec::new(),
        table: "results/reads/read_quality.tsv".into(),
        figures: Vec::new(),
        figure_notes: Vec::new(),
        multiqc_report: Some("results/reads/multiqc_report.html".into()),
    }));
    let quality_page = QualityPage {
        route: ReadsRoute::Quick,
        quality: Some(measured),
        figures: Vec::new(),
        pills: None,
        also_run: false,
        also_count: false,
        compare: None,
        leave_out: None,
        left_out: Vec::new(),
        library_samples: Default::default(),
        wide: false,
        experiments: Vec::new(),
        run_samples: Some(8),
    };
    let nothing: view::Act = Rc::new(|| {});
    let quality_actions = QualityActions {
        way: Rc::new(|_| {}),
        open_report: nothing.clone(),
        also_run: nothing.clone(),
        also_count: nothing.clone(),
        leave_out: Rc::new(|_| {}),
        next: nothing,
    };
    view()
        .w(px(1000.0))
        .child(
            view()
                .test_id("made-quality")
                .child(quality::body(quality_page, &quality_actions)),
        )
        .child(
            view()
                .test_id("there")
                .child(counted_body(&lncap(), Some(counted), Some(open))),
        )
        .child(
            view()
                .test_id("gone")
                .child(counted_body(&lncap(), Some(counted), None)),
        )
        .child(
            view()
                .test_id("from-pipeline")
                .child(counted_body(&lncap(), Some(pipeline), None)),
        )
}

#[test]
fn an_experiments_analysis_says_where_it_was_counted() {
    let mut app = headless::<MadeAnalysis>(2000.0);
    app.wait_for_within("id:there >> text:Count the reads", LIMIT)
        .unwrap();
    for words in [
        "Counted in Run 2026-12-15, with 6 samples of 2 other experiments; these 2 samples’ counts were added up on their own.",
        "veh_1",
        "31.4 million",
        "88.4%",
        "ISR",
        "add-up-counts.sh",
    ] {
        assert!(
            has(&app, &format!("id:there >> {}", text_contains(words))),
            "{words}"
        );
    }
    assert!(has(&app, "id:there >> id:counted-in-open-run"));
    assert!(has(
        &app,
        &format!(
            "id:made-quality >> {}",
            text_contains("MultiQC’s page of the whole run, with its 8 samples, in the Viewer.")
        )
    ));
    // The run moved or deleted: the line stays, without Open the Run.
    assert!(has(&app, "id:gone >> id:counted-in"));
    assert!(!has(&app, "id:gone >> id:counted-in-open-run"));
    // Made from the full pipeline's counts: STAR's share, and the
    // alignments left in the run.
    assert!(has(
        &app,
        &format!("id:there >> {}", text_contains("Counted"))
    ));
    assert!(has(
        &app,
        &format!("id:from-pipeline >> {}", text_contains("Aligned"))
    ));
    assert!(has(
        &app,
        &format!(
            "id:from-pipeline >> {}",
            text_contains("the run keeps its counting and the full pipeline’s alignments")
        )
    ));
    assert!(!has(
        &app,
        &format!("id:there >> {}", text_contains("alignments"))
    ));
    let one = CountedIn {
        other_samples: 1,
        other_experiments: 1,
        ..lncap()
    };
    assert_eq!(
        counted_words(&one, 1),
        "Counted in Run 2026-12-15, with 1 sample of 1 other experiment; this sample’s counts were added up on its own."
    );
}

#[test]
fn recent_names_a_run_of_several_and_its_experiments_analyses() {
    use crate::welcome::reads_word;
    let progress = |done: bool| ReadsSampleProgress {
        name: "s".into(),
        stage: if done {
            ReadsSampleStage::Done
        } else {
            ReadsSampleStage::Counting
        },
        reads: None,
        percent_counted: None,
        library_type: None,
        message: None,
        cells: None,
    };
    let run = |stage: ReadsStage, completed: usize| ReadsRunState {
        stage,
        started_at: Some(1),
        completed_samples: completed,
        samples: (0..16).map(|i| progress(i < completed)).collect(),
        experiments: 3,
        ..Default::default()
    };
    let word = |state: ReadsRunState| reads_word(&state).map(|(w, _)| w);
    assert_eq!(
        word(run(ReadsStage::CountingSamples, 4)).as_deref(),
        Some("Counting: sample 5 of 16")
    );
    assert_eq!(
        word(run(ReadsStage::Done, 16)).as_deref(),
        Some("Counts ready · 3 experiments")
    );
    assert_eq!(
        word(run(ReadsStage::Stopped, 4)).as_deref(),
        Some("Stopped · 4 of 16 samples counted")
    );
    assert_eq!(word(run(ReadsStage::NotStarted, 0)), None);
    // An experiment's analysis made from it.
    let made = ReadsRunState {
        stage: ReadsStage::Done,
        counted_in: Some("Run 2026-12-15".into()),
        ..Default::default()
    };
    assert_eq!(word(made).as_deref(), Some("From Run 2026-12-15"));
    // A bulk count of one experiment says nothing, as before.
    let one = ReadsRunState {
        experiments: 0,
        ..run(ReadsStage::Done, 16)
    };
    assert_eq!(word(one), None);
}

/// The table at the window's first size: Make Analysis and Into the Plan…
/// were past its edge, with no way there.
#[component]
fn FirstSize() -> impl IntoElement {
    step_drawing("first", Some(counted_run()), true, |_| {}).w(default_table_viewport())
}

#[test]
fn the_experiments_table_scrolls_to_its_buttons() {
    let mut app = headless::<FirstSize>(3000.0);
    goes_on(&mut app, "id:experiments-table");
}

/// The step's table and an experiment's own, with long names.
#[component]
fn LongExperiments() -> impl IntoElement {
    use crate::quick::guided::whole_tables::LONG;
    let mut run = made(counted_run(), &[0]);
    let long = "LNCaP shTP53 with R1881 for 24 hours";
    for experiment in &mut run.experiments {
        experiment.name = long.into();
        experiment.folder_name = long.into();
    }
    run.experiments[2].samples = (1..=12).map(|n| format!("{}_{n}", LONG[0])).collect();
    run.outside = LONG.map(str::to_string).to_vec();
    let mut deleted = run.clone();
    deleted.experiments[0].analysis_missing = true;
    let counted: &'static ReadsRunState = Box::leak(Box::new(ReadsRunState {
        samples: LONG
            .map(|name| ReadsSampleProgress {
                reads: Some(1_031_400_000),
                percent_counted: Some(100.0),
                library_type: Some("ISR".into()),
                ..progress(name, ReadsSampleStage::Done)
            })
            .to_vec(),
        ..Default::default()
    }));
    view()
        .child(step_drawing("some", Some(run.clone()), true, |_| {}))
        .child(step_drawing("deleted", Some(deleted), true, |_| {}))
        .child(step_drawing("early", Some(run), false, |_| {}))
        .child(counted_body(&lncap(), Some(counted), None))
}

#[test]
fn the_experiments_tables_cut_nothing_at_any_size() {
    crate::quick::guided::whole_tables::nothing_cut(
        &[
            "id:some >> id:experiments-table",
            "id:deleted >> id:experiments-table",
            "id:early >> id:experiments-table",
            "id:counted-in-samples",
        ],
        || config::<LongExperiments>(4000.0),
    );
}
