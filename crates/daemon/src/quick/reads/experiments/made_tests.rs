//! Phase 2 (`docs/design/experiment-groups-plan.md`, section 9): each
//! experiment's analysis, made beside the run, stands alone when the run
//! is moved and then deleted; Move to… changes only the two experiments'
//! analyses; a sample the run made unique gets its own name back.

use std::fs;
use std::path::{Path, PathBuf};

use sandhill_proto::{
    GuidedStatus, GuidedStepId, READS_COUNTS, ReadsFile, ReadsLane, ReadsOrganism, ReadsRoute,
    ReadsSample, ReadsSelection, ReadsStage,
};

use super::tests::{alone, quant, r_with_tximport, reference, transcript};
use super::{adding, analyses};
use crate::quick::guided;
use crate::quick::reads::{counts, run, summary};
use crate::quick::test_common::tempdir;

const LNCAP: &str = "LNCaP DHT";
const MCF7: &str = "MCF7 siTP53";
const HUVEC: &str = "HUVEC hypoxia";
const RUN_NAME: &str = "Run 2026-12-15";

/// A sample, its experiment and its reads on each of six genes.
type Sample = (&'static str, &'static str, [f64; 6]);

/// Each gene's one transcript and its length.
const LENGTHS: [f64; 6] = [1500., 800., 1200., 2000., 600., 1000.];

/// Eight human samples in three experiments, each experiment's genes
/// expressed its own way. DHT_2's counts are MCF7's: in the wrong
/// experiment, as the Experiments step's first line should say.
const RUN: [Sample; 8] = [
    ("veh_1", LNCAP, [800., 400., 200., 100., 50., 25.]),
    ("veh_2", LNCAP, [760., 420., 190., 110., 45., 30.]),
    ("DHT_1", LNCAP, [900., 380., 230., 90., 60., 20.]),
    ("DHT_2", LNCAP, [30., 45., 110., 190., 420., 760.]),
    ("siNT_1", MCF7, [25., 50., 100., 200., 400., 800.]),
    ("siTP53_1", MCF7, [20., 60., 90., 230., 380., 900.]),
    ("normoxia_1", HUVEC, [100., 800., 25., 400., 50., 200.]),
    ("hypoxia_1", HUVEC, [120., 700., 30., 450., 40., 260.]),
];

/// A sample's Salmon results: one transcript for each gene.
fn salmon(reads: &[f64; 6]) -> String {
    let rows: Vec<(String, f64, f64)> = (0..6)
        .map(|g| (format!("T{}", g + 1), LENGTHS[g], reads[g]))
        .collect();
    let rows: Vec<(&str, f64, f64)> = rows.iter().map(|(t, l, r)| (t.as_str(), *l, *r)).collect();
    quant(&rows)
}

/// A counted run, made as Start an Analysis makes one from a sequencer's
/// folder, with each sample's results where Count the reads leaves them,
/// the run's table added up with R and handed over.
struct Counted {
    _dir: crate::quick::test_common::TempDir,
    top: PathBuf,
    parent: PathBuf,
    run: PathBuf,
    rscript: PathBuf,
    annotation: PathBuf,
}

fn fastp(reads: u64) -> String {
    format!(
        r#"{{"summary":{{"before_filtering":{{"total_reads":{}}},"after_filtering":{{"total_reads":{}}}}},"duplication":{{"rate":0.12}}}}"#,
        reads * 2,
        reads * 2 - reads / 10
    )
}

fn counted_run(rscript: &Path) -> Counted {
    let dir = tempdir().unwrap();
    let top = dir.path().canonicalize().unwrap();
    let sequencer = top.join("sequencer");
    let parent = top.join("Analyses");
    fs::create_dir_all(&sequencer).unwrap();
    fs::create_dir_all(&parent).unwrap();
    let annotation = top.join("annotation.gtf");
    fs::write(
        &annotation,
        (1..=6)
            .map(|g| transcript(&format!("T{g}"), &format!("G{g}"), &format!("GENE{g}")))
            .collect::<Vec<_>>()
            .join("\n")
            + "\n",
    )
    .unwrap();
    let samples = RUN
        .iter()
        .map(|(name, experiment, _)| {
            let file = |mate: u8| {
                let path = sequencer.join(format!("{name}_S1_L001_R{mate}_001.fastq.gz"));
                fs::write(&path, format!("reads of {name} {mate}")).unwrap();
                ReadsFile {
                    path: path.to_string_lossy().into_owned(),
                    bytes: 20,
                }
            };
            ReadsSample {
                name: (*name).into(),
                included: true,
                lanes: vec![ReadsLane {
                    lane: "L001".into(),
                    run: None,
                    read1: file(1),
                    read2: Some(file(2)),
                }],
                sample_name: None,
                kit: None,
                expected_cells: None,
                experiment: Some((*experiment).into()),
            }
        })
        .collect();
    let run = crate::quick::reads::create(
        parent.to_str().unwrap(),
        RUN_NAME,
        ReadsSelection {
            organism: ReadsOrganism::Human,
            reference: None,
            samples,
            sample_sheet: None,
        },
        None,
    )
    .unwrap();
    for (name, _, rows) in &RUN {
        let at = run.join(format!("results/reads/samples/{name}"));
        fs::create_dir_all(at.join("salmon")).unwrap();
        fs::write(at.join("salmon/quant.sf"), salmon(rows)).unwrap();
        fs::write(at.join("hashes.tsv"), "").unwrap();
        fs::write(at.join("complete"), "60").unwrap();
        fs::write(at.join(format!("{name}-L1.fastp.json")), fastp(20_000_000)).unwrap();
    }
    crate::quick::run::write_templates(&run).unwrap();
    let all: Vec<&str> = RUN.iter().map(|(name, _, _)| *name).collect();
    alone(rscript, &run, &annotation, &all, &run.join("results/reads"));
    {
        let _record = guided::record_lock(&run).unwrap();
        let mut analysis = guided::read(&run).unwrap();
        analysis.reads.as_mut().unwrap().reference = Some(reference());
        counts::set_input(&run, &mut analysis, READS_COUNTS).unwrap();
        guided::save_record(&run, &analysis).unwrap();
    }
    adding::save_settings(
        &run,
        ReadsRoute::Quick,
        adding::Settings {
            rscript: rscript.to_owned(),
            annotation: annotation.clone(),
        },
    )
    .unwrap();
    Counted {
        _dir: dir,
        top,
        parent,
        run,
        rscript: rscript.to_owned(),
        annotation,
    }
}

impl Counted {
    /// The table counting `samples` alone gives, added up in the run.
    fn alone(&self, samples: &[&str], label: &str) -> String {
        alone(
            &self.rscript,
            &self.run,
            &self.annotation,
            samples,
            &self.top.join(format!("alone-{label}")),
        )
    }
}

fn status(project: &Path, id: GuidedStepId) -> GuidedStatus {
    guided::read(project)
        .unwrap()
        .steps
        .iter()
        .find(|step| step.id == id)
        .unwrap()
        .status
}

/// The made analysis works with nothing of the run: its counting's state,
/// its Read quality, its reads, its Methods, and its script making the
/// same table again from its own copies of the Salmon results.
fn works_alone(project: &Path, table: &str, samples: &[&str]) {
    let analysis = guided::read(project).unwrap();
    let state = run::state(project, None).unwrap();
    assert_eq!(state.stage, ReadsStage::Done);
    assert_eq!(state.completed_samples, samples.len());
    assert!(state.counts_in_use);
    assert_eq!(state.counted_in.as_deref(), Some(RUN_NAME));
    // Open the Run only while the run is where it was.
    assert!(state.run_folder.is_none());
    let quality = run::read_quality(project).unwrap().unwrap();
    let measured: Vec<&str> = quality.samples.iter().map(|s| s.sample.as_str()).collect();
    assert_eq!(measured, samples);
    assert_eq!(quality.samples[0].reads, Some(20_000_000));
    let reads = crate::quick::reads::samples(project, &analysis).unwrap();
    assert_eq!(reads.len(), samples.len());
    let done: Vec<_> = analysis
        .steps
        .iter()
        .filter(|step| step.status == GuidedStatus::Done)
        .collect();
    let methods = summary::quick_methods(&analysis, &done).unwrap();
    assert!(
        methods.contains(
            "These samples were counted in one run with 4 samples of 2 other experiments; each sample was counted on its own, and the gene counts were added up from this experiment’s samples only."
        ),
        "{methods}"
    );
    assert!(methods.ends_with("The steps are in count-reads.sh and add-up-counts.sh."));
    // Counting is the run's.
    assert!(analyses::refuse_made(project).is_err());
    // Its own script makes its table again, from its own copies.
    fs::remove_file(project.join(READS_COUNTS)).unwrap();
    adding::run_script(
        project,
        &project.join("results/reads"),
        &project.join(adding::SCRIPT),
    )
    .unwrap();
    assert_eq!(
        fs::read_to_string(project.join(READS_COUNTS)).unwrap(),
        table
    );
}

#[test]
fn each_experiments_analysis_stands_alone() {
    let Some(rscript) = r_with_tximport() else {
        eprintln!("skipping the experiments' analyses: R with tximport is needed");
        return;
    };
    let run = counted_run(&rscript);
    // Before: the Experiments step's facts.
    let before = analyses::state(&run.run).unwrap();
    let names: Vec<&str> = before.experiments.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, [LNCAP, MCF7, HUVEC]);
    assert!(before.compared);
    assert_eq!(before.unlike.len(), 1, "{:?}", before.unlike);
    assert_eq!(before.unlike[0].sample, "DHT_2");
    assert_eq!(before.unlike[0].like, MCF7);
    assert!(before.outside.is_empty());
    assert_eq!(before.experiments[0].folder_name, LNCAP);
    assert!(before.experiments.iter().all(|e| e.analysis.is_none()));

    let made = analyses::make(&run.run, &[LNCAP.into(), MCF7.into(), HUVEC.into()]).unwrap();
    assert_eq!(made, [LNCAP, MCF7, HUVEC].map(|name| run.parent.join(name)));
    let after = analyses::state(&run.run).unwrap();
    assert!(
        after
            .experiments
            .iter()
            .all(|e| e.analysis.is_some() && !e.analysis_missing)
    );
    assert_eq!(
        status(&run.run, GuidedStepId::Experiments),
        GuidedStatus::Done
    );
    // Made again: nothing new.
    assert!(
        analyses::make(&run.run, &[LNCAP.into()])
            .unwrap()
            .is_empty()
    );

    let lncap = &made[0];
    let analysis = guided::read(lncap).unwrap();
    let reads = analysis.reads.as_ref().unwrap();
    let counted_in = reads.counted_in.as_ref().unwrap();
    assert_eq!(counted_in.run_name, RUN_NAME);
    assert_eq!(counted_in.experiment, LNCAP);
    assert_eq!(
        (counted_in.other_samples, counted_in.other_experiments),
        (4, 2)
    );
    let samples = ["veh_1", "veh_2", "DHT_1", "DHT_2"];
    let own: Vec<&str> = reads
        .selection
        .samples
        .iter()
        .map(|s| s.name.as_str())
        .collect();
    assert_eq!(own, samples);
    assert!(!reads.selection.has_experiments());
    // An ordinary Bulk RNA-seq analysis: Experiment design skipped first,
    // its reads steps done, Your samples next.
    assert_eq!(analysis.steps[0].id, GuidedStepId::Design);
    for id in [GuidedStepId::Reads, GuidedStepId::CountReads] {
        assert_eq!(status(lncap, id), GuidedStatus::Done, "{id:?}");
    }
    assert_ne!(
        status(lncap, GuidedStepId::ReadQuality),
        GuidedStatus::NotRun
    );
    assert_eq!(status(lncap, GuidedStepId::Samples), GuidedStatus::NotRun);
    let count = analysis
        .steps
        .iter()
        .find(|step| step.id == GuidedStepId::CountReads)
        .unwrap();
    assert_eq!(count.history[0].made_from.as_deref(), Some(RUN_NAME));
    // Its table is its experiment's own adding up: counting it alone.
    let table = fs::read_to_string(lncap.join(READS_COUNTS)).unwrap();
    assert_eq!(table, run.alone(&samples, "lncap"));
    // The FASTQ links point at the sequencer's files, as the run's do.
    for input in analysis
        .inputs
        .iter()
        .filter(|i| i.role == sandhill_proto::GuidedInputRole::Fastq)
    {
        let target = fs::read_link(lncap.join(&input.file)).unwrap();
        assert!(target.starts_with(run.top.join("sequencer")), "{target:?}");
    }

    // The run moved, then deleted: the analysis works as before.
    assert_eq!(
        run::state(lncap, None).unwrap().run_folder.as_deref(),
        run.run.to_str()
    );
    // Recent: the run says how many analyses keep their counts.
    let run_state = run::state(&run.run, None).unwrap();
    assert_eq!((run_state.experiments, run_state.made), (3, 3));
    let moved = run.top.join("moved run");
    fs::rename(&run.run, &moved).unwrap();
    works_alone(lncap, &table, &samples);
    fs::remove_dir_all(&moved).unwrap();
    works_alone(lncap, &table, &samples);
}

#[test]
fn moving_a_sample_changes_only_its_two_experiments_analyses() {
    let Some(rscript) = r_with_tximport() else {
        eprintln!("skipping Move to…: R with tximport is needed");
        return;
    };
    let run = counted_run(&rscript);
    let made = analyses::make(&run.run, &[LNCAP.into(), MCF7.into(), HUVEC.into()]).unwrap();
    // Each analysis has gone on: its groups set, its changed genes found.
    for project in &made {
        let _record = guided::record_lock(project).unwrap();
        let mut analysis = guided::read(project).unwrap();
        for step in &mut analysis.steps {
            if matches!(step.id, GuidedStepId::Samples | GuidedStepId::Changed) {
                step.status = GuidedStatus::Done;
            }
        }
        guided::save_record(project, &analysis).unwrap();
    }
    let huvec_before = fs::read(made[2].join(".sandhill/analysis.json")).unwrap();

    analyses::move_sample(&run.run, "DHT_2", Some(" mcf7 SITP53 ".into())).unwrap();

    // The run: DHT_2 in MCF7 siTP53 now, both added up again.
    let state = analyses::state(&run.run).unwrap();
    assert!(state.unlike.is_empty(), "{:?}", state.unlike);
    assert_eq!(
        state.experiments[1].samples,
        ["DHT_2", "siNT_1", "siTP53_1"]
    );
    // The two analyses take the change; their later steps go out of date.
    for (project, samples) in [
        (&made[0], vec!["veh_1", "veh_2", "DHT_1"]),
        (&made[1], vec!["DHT_2", "siNT_1", "siTP53_1"]),
    ] {
        for id in [GuidedStepId::Samples, GuidedStepId::Changed] {
            assert_eq!(status(project, id), GuidedStatus::OutOfDate, "{id:?}");
        }
        assert_ne!(
            status(project, GuidedStepId::ReadQuality),
            GuidedStatus::OutOfDate
        );
        let analysis = guided::read(project).unwrap();
        let own: Vec<&str> = analysis
            .reads
            .as_ref()
            .unwrap()
            .selection
            .samples
            .iter()
            .map(|s| s.name.as_str())
            .collect();
        assert_eq!(own, samples);
        let linked: std::collections::BTreeSet<&str> = analysis
            .inputs
            .iter()
            .filter(|i| i.role == sandhill_proto::GuidedInputRole::Fastq)
            .filter_map(|i| i.sample.as_deref())
            .collect();
        assert_eq!(linked, samples.iter().copied().collect());
        assert_eq!(
            fs::read_to_string(project.join(READS_COUNTS)).unwrap(),
            run.alone(&samples, &samples.join("-"))
        );
        let count = analysis
            .steps
            .iter()
            .find(|step| step.id == GuidedStepId::CountReads)
            .unwrap();
        let change = &count.history.last().unwrap().changes[0];
        assert_eq!(
            (
                change.label.as_str(),
                change.from.as_deref(),
                change.to.as_str()
            ),
            ("DHT_2", Some(LNCAP), MCF7)
        );
    }
    assert!(!made[0].join("results/reads/samples/DHT_2").exists());
    assert!(
        made[1]
            .join("results/reads/samples/DHT_2/salmon/quant.sf")
            .is_file()
    );
    // The third is as it was.
    assert_eq!(
        fs::read(made[2].join(".sandhill/analysis.json")).unwrap(),
        huvec_before
    );
    // An experiment's last sample stays while its analysis is made.
    analyses::move_sample(&run.run, "hypoxia_1", None).unwrap();
    let error = analyses::move_sample(&run.run, "normoxia_1", Some(LNCAP.into())).unwrap_err();
    assert!(format!("{error:#}").contains("the last sample of HUVEC hypoxia"));
}

#[test]
fn counting_again_changes_only_the_analyses_whose_counts_changed() {
    let Some(rscript) = r_with_tximport() else {
        eprintln!("skipping counting again: R with tximport is needed");
        return;
    };
    let run = counted_run(&rscript);
    let made = analyses::make(&run.run, &[LNCAP.into(), MCF7.into(), HUVEC.into()]).unwrap();
    for project in &made {
        let _record = guided::record_lock(project).unwrap();
        let mut analysis = guided::read(project).unwrap();
        for step in &mut analysis.steps {
            if matches!(step.id, GuidedStepId::Samples | GuidedStepId::Changed) {
                step.status = GuidedStatus::Done;
            }
        }
        guided::save_record(project, &analysis).unwrap();
    }
    let records = || -> Vec<Vec<u8>> {
        made.iter()
            .map(|project| fs::read(project.join(".sandhill/analysis.json")).unwrap())
            .collect()
    };
    let before = records();
    // The run counted again with the same counts: nothing changes.
    adding::add_up(&run.run, ReadsRoute::Quick, None).unwrap();
    analyses::refresh_made(&run.run).unwrap();
    assert_eq!(records(), before);

    // siNT_1 counted again (Continue Counting after it failed): its
    // counts differ, so MCF7 siTP53's analysis takes them.
    let again = [30., 55., 95., 210., 390., 820.];
    fs::write(
        run.run.join("results/reads/samples/siNT_1/salmon/quant.sf"),
        salmon(&again),
    )
    .unwrap();
    let all: Vec<&str> = RUN.iter().map(|(name, _, _)| *name).collect();
    alone(
        &rscript,
        &run.run,
        &run.annotation,
        &all,
        &run.run.join("results/reads"),
    );
    adding::add_up(&run.run, ReadsRoute::Quick, None).unwrap();
    analyses::refresh_made(&run.run).unwrap();
    let after = records();
    assert_eq!(after[0], before[0]);
    assert_eq!(after[2], before[2]);
    let samples = ["siNT_1", "siTP53_1"];
    assert_eq!(
        fs::read_to_string(made[1].join(READS_COUNTS)).unwrap(),
        run.alone(&samples, "again")
    );
    assert_eq!(
        fs::read_to_string(made[1].join("results/reads/samples/siNT_1/salmon/quant.sf")).unwrap(),
        salmon(&again)
    );
    for id in [GuidedStepId::Samples, GuidedStepId::Changed] {
        assert_eq!(status(&made[1], id), GuidedStatus::OutOfDate, "{id:?}");
    }
    let analysis = guided::read(&made[1]).unwrap();
    let count = analysis
        .steps
        .iter()
        .find(|step| step.id == GuidedStepId::CountReads)
        .unwrap();
    let change = &count.history.last().unwrap().changes[0];
    assert_eq!(
        (
            change.label.as_str(),
            change.from.as_deref(),
            change.to.as_str()
        ),
        (
            "Counts",
            None,
            "added up again after Run 2026-12-15 counted again"
        )
    );
}

#[test]
fn a_name_the_run_made_unique_is_plain_in_its_experiments_analysis() {
    let sample = |name: &str, experiment: &str| ReadsSample {
        name: name.into(),
        included: true,
        lanes: Vec::new(),
        sample_name: None,
        kit: None,
        expected_cells: None,
        experiment: Some(experiment.into()),
    };
    let selection = ReadsSelection {
        organism: ReadsOrganism::Human,
        reference: None,
        samples: vec![
            sample("ctrl_1", "A"),
            sample("ctrl_2", "A"),
            sample("ctrl_1.2", "B"),
            sample("ctrl_2.2", "B"),
            sample("treated_1.2", "B"),
        ],
        sample_sheet: None,
    };
    let names = |samples: &[&str]| {
        analyses::own_names_for_tests(
            &selection,
            &samples.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
        )
    };
    // B's ctrl_1.2 and ctrl_2.2 were made unique beside A's; treated_1.2
    // is its own name.
    assert_eq!(
        names(&["ctrl_1.2", "ctrl_2.2", "treated_1.2"]),
        [
            ("ctrl_1.2".to_string(), "ctrl_1".to_string()),
            ("ctrl_2.2".to_string(), "ctrl_2".to_string())
        ]
        .into_iter()
        .collect()
    );
    assert!(names(&["ctrl_1", "ctrl_2"]).is_empty());
    // Both in one experiment: the names stay as the run has them.
    assert!(names(&["ctrl_1", "ctrl_1.2"]).is_empty());
}
