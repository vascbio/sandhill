//! Several experiments in one reads folder: the guess, the names, the
//! checks within each experiment and each experiment's adding up
//! (`docs/design/experiment-groups-plan.md`, section 9, phase 1).

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;
use std::process::Command;

use proptest::prelude::*;
use sandhill_proto::{
    ExperimentsFrom, ReadsCheckedSample, ReadsFailureKind, ReadsFile, ReadsIndex, ReadsLane,
    ReadsOrganism, ReadsQualitySample, ReadsReferenceOrigin, ReadsReferenceUsed, ReadsRoute,
    ReadsSample, ReadsSelection,
};

use super::*;
use crate::quick::reads::reference::tests::tool;
use crate::quick::test_common::tempdir;

fn file(path: &str) -> ReadsFile {
    ReadsFile {
        path: path.into(),
        bytes: 1000,
    }
}

/// A paired-end sample with a lane in each of `folders`.
fn sample(name: &str, folders: &[&str]) -> ReadsSample {
    ReadsSample {
        name: name.into(),
        included: true,
        lanes: folders
            .iter()
            .enumerate()
            .map(|(at, folder)| ReadsLane {
                lane: format!("L00{}", at + 1),
                run: None,
                read1: file(&format!("{folder}/{name}_L00{}_R1.fastq.gz", at + 1)),
                read2: Some(file(&format!("{folder}/{name}_L00{}_R2.fastq.gz", at + 1))),
            })
            .collect(),
        sample_name: None,
        kit: None,
        expected_cells: None,
        experiment: None,
    }
}

fn in_experiment(name: &str, experiment: Option<&str>) -> ReadsSample {
    ReadsSample {
        experiment: experiment.map(str::to_owned),
        ..sample(name, &["/reads"])
    }
}

fn selection(samples: Vec<ReadsSample>) -> ReadsSelection {
    ReadsSelection {
        organism: ReadsOrganism::Human,
        samples,
        sample_sheet: None,
        reference: None,
    }
}

fn guessed(guess: &sandhill_proto::ExperimentsGuess) -> Vec<(&str, &str)> {
    guess
        .samples
        .iter()
        .map(|(sample, experiment)| (sample.as_str(), experiment.as_str()))
        .collect()
}

#[test]
fn sub_folders_of_several_samples_are_experiments() {
    let samples = vec![
        sample("veh_1", &["/run/LNCaP_DHT"]),
        sample("DHT_1", &["/run/LNCaP_DHT"]),
        sample("siNT_1", &["/run/MCF7_siTP53"]),
        sample("siTP53_1", &["/run/MCF7_siTP53"]),
    ];
    let guess = suggest(&samples, None);
    assert_eq!(guess.from, Some(ExperimentsFrom::Folders));
    assert_eq!(
        guessed(&guess),
        [
            ("DHT_1", "LNCaP_DHT"),
            ("siNT_1", "MCF7_siTP53"),
            ("siTP53_1", "MCF7_siTP53"),
            ("veh_1", "LNCaP_DHT"),
        ]
    );
    // A facility's Project_X/Sample_Y/ folders: the project is the
    // experiment, not each sample's own folder.
    let samples = vec![
        sample("a1", &["/run/Project_A/Sample_a1"]),
        sample("a2", &["/run/Project_A/Sample_a2"]),
        sample("b1", &["/run/Project_B/Sample_b1"]),
        sample("b2", &["/run/Project_B/Sample_b2"]),
    ];
    let guess = suggest(&samples, None);
    assert_eq!(
        guessed(&guess),
        [
            ("a1", "Project_A"),
            ("a2", "Project_A"),
            ("b1", "Project_B"),
            ("b2", "Project_B")
        ]
    );
    // One sample alone in its folder, or a sample right in the reads
    // folder, isn't a sign of experiments.
    let samples = vec![
        sample("a1", &["/run/A"]),
        sample("a2", &["/run/A"]),
        sample("b1", &["/run/B"]),
    ];
    assert_eq!(suggest(&samples, None).from, None);
    let samples = vec![
        sample("a1", &["/run/A"]),
        sample("a2", &["/run/A"]),
        sample("b1", &["/run/B"]),
        sample("b2", &["/run/B"]),
        sample("c1", &["/run"]),
    ];
    assert_eq!(suggest(&samples, None).from, None);
}

#[test]
fn a_samples_lanes_in_two_folders_are_never_split() {
    let samples = vec![
        sample("a1", &["/run/A", "/run/B"]),
        sample("a2", &["/run/A"]),
        sample("b1", &["/run/B"]),
        sample("b2", &["/run/B"]),
    ];
    assert_eq!(suggest(&samples, None).from, None);
}

#[test]
fn a_sheets_experiment_column_names_the_experiments() {
    let dir = tempdir().unwrap();
    let sheet = dir.path().join("samples.csv");
    fs::write(
        &sheet,
        "Sample,condition,Experiment\nveh-1,veh,LNCaP DHT\nDHT-1,DHT,LNCaP DHT\nsiNT_1,siNT,MCF7 siTP53\nsiTP53_1,siTP53,\n",
    )
    .unwrap();
    let samples = vec![
        sample("veh_1", &["/run"]),
        sample("DHT_1", &["/run"]),
        sample("siNT_1", &["/run"]),
        sample("siTP53_1", &["/run"]),
    ];
    let guess = suggest(&samples, sheet.to_str());
    assert_eq!(guess.from, Some(ExperimentsFrom::Sheet));
    // Names alike apart from punctuation match; an empty cell is none.
    assert_eq!(
        guessed(&guess),
        [
            ("DHT_1", "LNCaP DHT"),
            ("siNT_1", "MCF7 siTP53"),
            ("veh_1", "LNCaP DHT")
        ]
    );
    // nf-core's sheet with Sample_Project, any case.
    fs::write(
        &sheet,
        "sample,fastq_1,fastq_2,strandedness,SAMPLE_PROJECT\nveh_1,a,b,auto,P1\nDHT_1,a,b,auto,P1\nsiNT_1,a,b,auto,P2\nsiTP53_1,a,b,auto,P2\n",
    )
    .unwrap();
    let guess = suggest(&samples, sheet.to_str());
    assert_eq!(guess.from, Some(ExperimentsFrom::Sheet));
    assert_eq!(guess.samples["siNT_1"], "P2");
    // One experiment in the column is none.
    fs::write(&sheet, "sample,experiment\nveh_1,P1\nDHT_1,P1\n").unwrap();
    assert_eq!(suggest(&samples, sheet.to_str()).from, None);
}

#[test]
fn the_names_first_part_names_experiments_only_with_groups_inside() {
    let names = |names: &[&str]| -> Vec<ReadsSample> {
        names.iter().map(|name| sample(name, &["/run"])).collect()
    };
    let guess = suggest(
        &names(&[
            "LNCaP_veh_1",
            "LNCaP_veh_2",
            "LNCaP_DHT_1",
            "LNCaP_DHT_2",
            "MCF7_siNT_1",
            "MCF7_siTP53_1",
        ]),
        None,
    );
    assert_eq!(guess.from, Some(ExperimentsFrom::Names));
    assert_eq!(guess.samples["LNCaP_DHT_2"], "LNCaP");
    assert_eq!(guess.samples["MCF7_siNT_1"], "MCF7");
    // Groups and replicates of one experiment.
    for one in [
        &["KO_1", "KO_2", "WT_1", "WT_2"][..],
        &["KO_rep1", "KO_rep2", "WT_rep1", "WT_rep2"],
        &["KO-1", "KO-2", "WT-1", "WT-2"],
        &["2024_KO_1", "2024_WT_1", "2025_KO_1", "2025_WT_1"],
        &["ctrl_1", "ctrl_2", "treated"],
    ] {
        assert_eq!(suggest(&names(one), None).from, None, "{one:?}");
    }
}

#[test]
fn names_are_settled_before_saving() {
    let mut chosen = selection(vec![
        in_experiment("a1", Some(" LNCaP DHT ")),
        in_experiment("a2", Some("lncap dht")),
        in_experiment("b1", Some("MCF7")),
        in_experiment("c1", Some("")),
    ]);
    normalise(&mut chosen, true).unwrap();
    let experiments: Vec<Option<&str>> = chosen
        .samples
        .iter()
        .map(|sample| sample.experiment.as_deref())
        .collect();
    assert_eq!(
        experiments,
        [Some("LNCaP DHT"), Some("LNCaP DHT"), Some("MCF7"), None]
    );
    assert_eq!(chosen.experiments(), ["LNCaP DHT", "MCF7"]);
    assert_eq!(chosen.samples_of("LNCaP DHT"), ["a1", "a2"]);

    // Every sample in one experiment: one experiment, as before.
    let mut one = selection(vec![
        in_experiment("a1", Some("A")),
        in_experiment("a2", Some("a")),
    ]);
    normalise(&mut one, true).unwrap();
    assert!(one.samples.iter().all(|sample| sample.experiment.is_none()));
    // A sample left out doesn't make two experiments of one.
    let mut left_out = selection(vec![
        in_experiment("a1", Some("A")),
        in_experiment("a2", Some("A")),
        ReadsSample {
            included: false,
            ..in_experiment("b1", Some("B"))
        },
    ]);
    normalise(&mut left_out, true).unwrap();
    assert!(!left_out.has_experiments());
    // One named experiment and samples in none are still two sets.
    let mut some = selection(vec![
        in_experiment("a1", Some("A")),
        in_experiment("b1", None),
    ]);
    normalise(&mut some, true).unwrap();
    assert!(some.has_experiments());
    assert_eq!(some.experiments(), ["A"]);
    // Not for ATAC-seq, ChIP-seq, single-cell or a plan.
    let mut other = selection(vec![
        in_experiment("a1", Some("A")),
        in_experiment("b1", Some("B")),
    ]);
    normalise(&mut other, false).unwrap();
    assert!(!other.has_experiments());
    // A name that can't name a folder is refused, with why.
    for bad in ["../up", "a/b", ".hidden", "a:b"] {
        let mut chosen = selection(vec![
            in_experiment("a1", Some(bad)),
            in_experiment("b1", Some("B")),
        ]);
        let error = normalise(&mut chosen, true).unwrap_err().to_string();
        assert!(error.contains("folder"), "{bad}: {error}");
    }
}

pub(super) fn reference() -> ReadsReferenceUsed {
    ReadsReferenceUsed {
        organism: ReadsOrganism::Human,
        release: "50".into(),
        genome: "GRCh38.p14".into(),
        index: ReadsIndex::Full,
        folder: "/refs/human-50/full".into(),
        salmon_version: "1.10.3".into(),
        origin: ReadsReferenceOrigin::Gencode,
    }
}

fn probe(sample: &str, library: &str) -> ReadsCheckedSample {
    ReadsCheckedSample {
        sample: sample.into(),
        examined: 1_000_000,
        percent_counted: 85.,
        library_type: Some(library.into()),
        kit: None,
    }
}

#[test]
fn the_quick_check_compares_library_types_within_each_experiment() {
    // Four stranded samples of one experiment, two unstranded of another.
    let probes = [
        probe("a1", "ISR"),
        probe("a2", "ISR"),
        probe("b1", "IU"),
        probe("a3", "ISR"),
        probe("b2", "IU"),
    ];
    let experiments: HashMap<String, String> = [
        ("a1", "A"),
        ("a2", "A"),
        ("a3", "A"),
        ("a4", "A"),
        ("b1", "B"),
        ("b2", "B"),
    ]
    .into_iter()
    .map(|(sample, experiment)| (sample.into(), experiment.into()))
    .collect();
    let completed = [("a4".to_owned(), "ISR".to_owned())];
    // Today's check, across the folder, stops the unstranded experiment.
    let across = crate::quick::reads::check::warnings(&probes, &["ISR".into()], &reference());
    assert_eq!(across.len(), 2);
    assert!(
        across
            .iter()
            .all(|issue| issue.kind == ReadsFailureKind::LibraryType)
    );
    // Within each experiment nothing differs.
    let within = crate::quick::reads::check::warnings_within(
        &probes,
        &completed,
        &experiments,
        &reference(),
    );
    assert!(within.is_empty(), "{within:?}");
    // A sample unlike its own experiment is still named, in its place.
    let probes = [
        probe("a1", "ISR"),
        probe("a2", "ISF"),
        probe("b1", "IU"),
        probe("a3", "ISR"),
        probe("b2", "IU"),
    ];
    let within = crate::quick::reads::check::warnings_within(
        &probes,
        &completed,
        &experiments,
        &reference(),
    );
    let named: Vec<_> = within
        .iter()
        .map(|issue| (issue.sample.as_deref(), issue.kind))
        .collect();
    assert_eq!(named, [(Some("a2"), ReadsFailureKind::LibraryType)]);
    // With one experiment it is today's check.
    let one =
        crate::quick::reads::check::warnings_within(&probes, &[], &HashMap::new(), &reference());
    assert_eq!(
        one,
        crate::quick::reads::check::warnings(&probes, &[], &reference())
    );
}

fn quality(sample: &str, reads: u64, library: &str) -> ReadsQualitySample {
    ReadsQualitySample {
        sample: sample.into(),
        paired: true,
        reads: Some(reads),
        kept: Some(reads),
        counted: Some(reads * 8 / 10),
        percent_kept: Some(100.),
        percent_counted: Some(80.),
        library_type: Some(library.into()),
        ..ReadsQualitySample::default()
    }
}

#[test]
fn read_quality_compares_reads_and_types_within_each_experiment() {
    use crate::quick::reads::summary;
    // An experiment sequenced at a fifth of the other's depth, on purpose,
    // with another kit.
    let samples = vec![
        quality("a1", 40_000_000, "ISR"),
        quality("a2", 42_000_000, "ISR"),
        quality("a3", 38_000_000, "ISR"),
        quality("a4", 41_000_000, "ISR"),
        quality("b1", 8_000_000, "IU"),
        quality("b2", 8_500_000, "IU"),
        quality("b3", 2_000_000, "IU"),
    ];
    let experiments: HashMap<String, String> = samples
        .iter()
        .map(|row| (row.sample.clone(), row.sample[..1].to_uppercase()))
        .collect();
    let across = summary::make_quality_for_tests(samples.clone(), &HashMap::new());
    let warned = |quality: &sandhill_proto::ReadsQuality| -> Vec<String> {
        quality
            .checks
            .iter()
            .filter(|check| check.outcome == sandhill_proto::GuidedOutcome::Warning)
            .map(|check| check.text.clone())
            .collect()
    };
    // Across the folder every sample of B is flagged twice.
    assert_eq!(warned(&across).len(), 6, "{:?}", warned(&across));
    let within = summary::make_quality_for_tests(samples, &experiments);
    assert_eq!(
        warned(&within),
        ["b3: 2.0 million read pairs, under a third of its experiment’s median (8.0 million)."]
    );
    assert!(within.summary.starts_with("7 samples in 2 experiments;"));
    assert!(
        within
            .checks
            .iter()
            .any(|check| check.text == "Library type: the same within each experiment.")
    );
}

fn guess_case(
    minimum_experiments: usize,
) -> impl Strategy<Value = (Vec<(String, Vec<usize>)>, usize)> {
    // Experiments of samples, each sample with 1 to 3 lanes; folders hold
    // their experiment's files, sometimes one folder per sample inside.
    (minimum_experiments..4, prop::bool::ANY).prop_flat_map(|(experiments, nested)| {
        (
            prop::collection::vec(prop::collection::vec(1usize..4, 1..5), experiments),
            Just(usize::from(nested)),
        )
            .prop_map(|(sizes, nested)| {
                let rows = sizes
                    .into_iter()
                    .enumerate()
                    .map(|(at, lanes)| (format!("Exp{at}"), lanes))
                    .collect();
                (rows, nested)
            })
    })
}

proptest! {
    /// Each sample gets one experiment or none, every guess names only the
    /// samples given with a name that can name a folder, a folder of one
    /// experiment gets none, and experiments of two or more samples each
    /// in their own folders are found as they are.
    #[test]
    fn the_guess_gives_each_sample_one_experiment_or_none(
        (experiments, nested) in guess_case(1),
    ) {
        let mut samples = Vec::new();
        let mut truth = BTreeMap::new();
        let mut number = 0;
        for (experiment, lanes) in &experiments {
            for lane_count in lanes {
                number += 1;
                let name = format!("S{number}");
                let folder = if nested == 1 {
                    format!("/run/{experiment}/Sample_{name}")
                } else {
                    format!("/run/{experiment}")
                };
                let folders = vec![folder.as_str(); *lane_count];
                samples.push(sample(&name, &folders));
                truth.insert(name, experiment.clone());
            }
        }
        let guess = suggest(&samples, None);
        for (sample, experiment) in &guess.samples {
            prop_assert!(samples.iter().any(|s| &s.name == sample));
            prop_assert!(check_name(experiment).is_ok());
        }
        let several = experiments.len() >= 2 && experiments.iter().all(|(_, lanes)| lanes.len() >= 2);
        if several {
            prop_assert_eq!(guess.from, Some(ExperimentsFrom::Folders));
            prop_assert_eq!(&guess.samples, &truth);
        } else {
            prop_assert!(guess.samples.is_empty());
            prop_assert_eq!(guess.from, None);
        }
        // Saved, the guess is one experiment or several, never one alone.
        let mut chosen = selection(samples.clone());
        for sample in &mut chosen.samples {
            sample.experiment = guess.samples.get(&sample.name).cloned();
        }
        normalise(&mut chosen, true).unwrap();
        prop_assert!(chosen.experiments().len() != 1 || chosen.samples.iter().any(|s| s.experiment.is_none()));
    }

    /// A sample whose lanes are in two experiments' folders is never split
    /// between them, nor put in one of them.
    #[test]
    fn a_guess_never_splits_a_samples_lanes(
        (experiments, _) in guess_case(2),
        moved in 0usize..20,
    ) {
        let mut samples = Vec::new();
        let mut number = 0;
        for (experiment, lanes) in &experiments {
            for lane_count in lanes {
                number += 1;
                let folder = format!("/run/{experiment}");
                samples.push(sample(&format!("S{number}"), &vec![folder.as_str(); *lane_count]));
            }
        }
        let at = moved % samples.len();
        let other = experiments
            .iter()
            .map(|(name, _)| format!("/run/{name}"))
            .find(|folder| !samples[at].lanes[0].read1.path.starts_with(&format!("{folder}/")))
            .unwrap();
        let name = samples[at].name.clone();
        samples[at].lanes.push(ReadsLane {
            lane: "L009".into(),
            run: None,
            read1: file(&format!("{other}/{name}_L009_R1.fastq.gz")),
            read2: None,
        });
        let guess = suggest(&samples, None);
        prop_assert_ne!(guess.from, Some(ExperimentsFrom::Folders));
    }
}

// The adding up per experiment, with R.

/// A transcript row of the test annotation.
pub(super) fn transcript(id: &str, gene: &str, name: &str) -> String {
    format!(
        "chr1\tHAVANA\ttranscript\t100\t900\t.\t+\t.\tgene_id \"{gene}\"; transcript_id \"{id}\"; gene_name \"{name}\";"
    )
}

/// One sample's Salmon results: each transcript with its effective length
/// and reads, so genes' lengths differ between the experiments.
pub(super) fn quant(rows: &[(&str, f64, f64)]) -> String {
    let mut text = String::from("Name\tLength\tEffectiveLength\tTPM\tNumReads\n");
    let per_base: f64 = rows.iter().map(|(_, length, reads)| reads / length).sum();
    for (name, length, reads) in rows {
        let tpm = reads / length / per_base * 1e6;
        text.push_str(&format!(
            "{name}\t{}\t{length:.3}\t{tpm:.6}\t{reads:.3}\n",
            (*length as u64) + 150
        ));
    }
    text
}

pub(super) fn r_with_tximport() -> Option<std::path::PathBuf> {
    let rscript = tool("Rscript")?;
    Command::new(&rscript)
        .args([
            "--vanilla",
            "-e",
            "quit(status=if(requireNamespace('tximport',quietly=TRUE)) 0 else 1)",
        ])
        .status()
        .is_ok_and(|exit| exit.success())
        .then_some(rscript)
}

/// quick.R's adding up of `samples` alone, as counting only them gives.
pub(super) fn alone(
    rscript: &Path,
    project: &Path,
    annotation: &Path,
    samples: &[&str],
    out: &Path,
) -> String {
    alone_from(
        rscript,
        project,
        annotation,
        samples,
        out,
        ReadsRoute::Quick,
    )
}

/// The same, from the Salmon results of the way named: the quick count's
/// or the full pipeline's.
pub(super) fn alone_from(
    rscript: &Path,
    project: &Path,
    annotation: &Path,
    samples: &[&str],
    out: &Path,
    route: ReadsRoute,
) -> String {
    fs::create_dir_all(out).unwrap();
    let mut list = String::from("sample\tquant\n");
    for sample in samples {
        list.push_str(&format!(
            "{sample}\t{}\n",
            adding::quant_file(route, sample)
        ));
    }
    fs::write(out.join("quant.tsv"), list).unwrap();
    let done = Command::new(rscript)
        .args([
            "--vanilla",
            "-e",
            "args <- commandArgs(TRUE); source(args[1]); invisible(sandhill_quick(list(action = \"tximport\", annotation = args[2], samples = args[3], directory = args[4])))",
        ])
        .arg(".sandhill/quick.R")
        .arg(annotation)
        .arg(out.join("quant.tsv"))
        .arg(out)
        .current_dir(project)
        .output()
        .unwrap();
    assert!(
        done.status.success(),
        "{}",
        String::from_utf8_lossy(&done.stderr)
    );
    fs::read_to_string(out.join("gene_counts.tsv")).unwrap()
}

/// A sample, its experiment, and each transcript's length and reads.
type Counted = (&'static str, &'static str, [(&'static str, f64, f64); 4]);

#[test]
fn each_experiment_is_added_up_as_counting_it_alone() {
    let Some(rscript) = r_with_tximport() else {
        eprintln!("skipping each experiment's adding up: R with tximport is needed");
        return;
    };
    let dir = tempdir().unwrap();
    let project = dir.path().canonicalize().unwrap();
    let annotation = project.join("annotation.gtf");
    fs::write(
        &annotation,
        [
            transcript("T1", "G1", "ONE"),
            transcript("T2", "G1", "ONE"),
            transcript("T3", "G2", "TWO"),
            transcript("T4", "G3", "THREE"),
        ]
        .join("\n")
            + "\n",
    )
    .unwrap();
    // Experiment A's library uses G1's long transcript, B's its short one,
    // so G1's length averaged over all samples is neither's.
    let results: [Counted; 4] = [
        (
            "a1",
            "A",
            [
                ("T1", 2000., 400.),
                ("T2", 500., 10.),
                ("T3", 900., 300.),
                ("T4", 1200., 50.),
            ],
        ),
        (
            "a2",
            "A",
            [
                ("T1", 2100., 500.),
                ("T2", 520., 20.),
                ("T3", 880., 250.),
                ("T4", 1150., 70.),
            ],
        ),
        (
            "b1",
            "B",
            [
                ("T1", 1900., 5.),
                ("T2", 480., 300.),
                ("T3", 870., 90.),
                ("T4", 1210., 400.),
            ],
        ),
        (
            "b2",
            "B",
            [
                ("T1", 2050., 8.),
                ("T2", 510., 350.),
                ("T3", 910., 120.),
                ("T4", 1190., 380.),
            ],
        ),
    ];
    for (sample, _, rows) in &results {
        let at = project.join(format!("results/reads/samples/{sample}/salmon"));
        fs::create_dir_all(&at).unwrap();
        fs::write(at.join("quant.sf"), quant(rows)).unwrap();
    }
    let mut analysis = crate::quick::reads::counts::tests::analysis();
    analysis.reads.as_mut().unwrap().selection = selection(
        results
            .iter()
            .map(|(sample, experiment, _)| in_experiment(sample, Some(experiment)))
            .collect(),
    );
    fs::create_dir_all(project.join(".sandhill")).unwrap();
    {
        let _record = crate::quick::guided::record_lock(&project).unwrap();
        crate::quick::guided::save_record(&project, &analysis).unwrap();
    }
    crate::quick::run::write_templates(&project).unwrap();
    // The run's own table of all samples, as Count the reads adds it up.
    let all: Vec<&str> = results.iter().map(|(sample, _, _)| *sample).collect();
    let run_table = alone(
        &rscript,
        &project,
        &annotation,
        &all,
        &project.join("results/reads"),
    );
    adding::save_settings(
        &project,
        ReadsRoute::Quick,
        adding::Settings {
            rscript: rscript.clone(),
            annotation: annotation.clone(),
        },
    )
    .unwrap();
    adding::add_up(&project, ReadsRoute::Quick, None).unwrap();
    let mut whole_differs = false;
    for experiment in ["A", "B"] {
        let samples: Vec<&str> = results
            .iter()
            .filter(|(_, e, _)| *e == experiment)
            .map(|(sample, _, _)| *sample)
            .collect();
        let made = fs::read_to_string(adding::folder(&project, experiment).join("gene_counts.tsv"))
            .unwrap();
        let on_its_own = alone(
            &rscript,
            &project,
            &annotation,
            &samples,
            &project.join(format!("alone-{experiment}")),
        );
        assert_eq!(made, on_its_own, "{experiment}");
        // The whole run's columns for these samples aren't the same: the
        // reason each experiment is added up on its own.
        let columns = |table: &str| -> Vec<String> {
            let mut lines = table.lines();
            let header: Vec<&str> = lines.next().unwrap().split('\t').collect();
            let keep: Vec<usize> = header
                .iter()
                .enumerate()
                .filter(|(_, name)| samples.contains(name))
                .map(|(at, _)| at)
                .collect();
            lines
                .map(|line| {
                    let cells: Vec<&str> = line.split('\t').collect();
                    keep.iter()
                        .map(|&at| cells[at])
                        .collect::<Vec<_>>()
                        .join("\t")
                })
                .collect()
        };
        whole_differs |= columns(&made) != columns(&run_table);
    }
    assert!(
        whole_differs,
        "the whole run's adding up should differ here"
    );
    // Every sample through one experiment's adding up is the run's table.
    let settings = adding::settings(&project, ReadsRoute::Quick).unwrap();
    let counted = adding::counted(&project, ReadsRoute::Quick).unwrap();
    let planned = adding::planned(&settings, &counted, &all, "Everything").unwrap();
    let everything = adding::folder(&project, "Everything");
    fs::create_dir_all(&everything).unwrap();
    fs::write(everything.join(adding::LIST), &planned.list).unwrap();
    fs::write(everything.join(adding::SCRIPT), &planned.script).unwrap();
    adding::run_script(&project, &everything, &everything.join(adding::SCRIPT)).unwrap();
    assert_eq!(
        fs::read_to_string(everything.join("gene_counts.tsv")).unwrap(),
        run_table
    );
    // The same samples again: nothing is added up twice.
    let stamp = fs::metadata(adding::folder(&project, "A").join("gene_counts.tsv"))
        .unwrap()
        .modified()
        .unwrap();
    adding::add_up(&project, ReadsRoute::Quick, None).unwrap();
    assert_eq!(
        fs::metadata(adding::folder(&project, "A").join("gene_counts.tsv"))
            .unwrap()
            .modified()
            .unwrap(),
        stamp
    );
}
