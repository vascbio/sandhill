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
