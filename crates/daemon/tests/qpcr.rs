//! The RT-qPCR Guide through the daemon's own requests
//! (`docs/design/western-qpcr-plan.md`, phase 1): exports found and
//! linked, Your plates with Sample and Target the wrong way round (Q1044,
//! Q1052), wells of another target (Q1053), Targets, Your samples, and
//! Replicates and blanks with a well left out, then (phase 2) Reference
//! genes and the report's RT-qPCR parts. The exports are made up by the
//! test, in a CFX's layout, and carry no species. No kernel runs here:
//! Compare groups' R is tested in `qpcr_r.rs`.

use crate::common;

use std::fs;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use sandhill_proto::client::Client;
use sandhill_proto::*;
use tokio::process::Child;

async fn daemon(root: &Path) -> (Client, Child) {
    let home = root.join("home");
    fs::create_dir(&home).unwrap();
    let state = root.join("state");
    let mut command =
        common::subprocess::isolated_daemon(env!("CARGO_BIN_EXE_sandhilld"), &state, &home);
    command
        .stdin(Stdio::null())
        .stderr(fs::File::create(root.join("daemon.log")).unwrap())
        .kill_on_drop(true);
    let child = command.spawn().unwrap();
    let client = common::subprocess::connect_when_ready(
        &state.join("sandhilld.sock"),
        Duration::from_millis(25),
    )
    .await
    .unwrap();
    (client, child)
}

const SAMPLES: [&str; 3] = ["Veh_1", "Veh_2", "R1881_1"];

/// One CFX plate of one gene, as phase 0's Kerwin files were: the sample
/// in Target, the well's place in its group in Sample, the gene only in
/// the file's name. `extra`: three more wells of R1881_1 under the same
/// names, measured with another primer pair.
fn plate(folder: &Path, gene: &str, base: f64, melt: f64, extra: Option<(f64, f64)>) {
    let mut cq = String::from(
        ",Well,Fluor,Target,Content,Sample,Biological Set Name,Cq,Cq Mean,Cq Std. Dev,Starting Quantity (SQ)\n",
    );
    let mut peaks =
        String::from(",Well,Fluor,Content,Target,Sample,Melt Temperature,Peak Height\n");
    for (col, sample) in SAMPLES.iter().enumerate() {
        for row in 0..3 {
            let well = format!("{}{:02}", (b'A' + row) as char, col + 1);
            let value = base + col as f64 * 0.5 + f64::from(row) * 0.05;
            // R1881_1's third well is far from both of the others.
            let value = if col == 2 && row == 2 {
                value + 9.0
            } else {
                value
            };
            cq.push_str(&format!(
                ",{well},SYBR,{sample},Unkn-{},Sample {},,{value:.2},,,\n",
                col + 1,
                row + 1
            ));
            peaks.push_str(&format!(
                ",{well},SYBR,Unkn,{sample},Sample {},{melt:.1},300\n",
                row + 1
            ));
        }
    }
    cq.push_str(",D01,SYBR,,NTC,,,NaN,,,\n");
    peaks.push_str(",D01,SYBR,NTC,,,None,\n");
    if let Some((value, other)) = extra {
        for i in 0..3 {
            let well = format!("D{:02}", 5 + i);
            cq.push_str(&format!(
                ",{well},SYBR,R1881_1,Unkn-3,Sample {},,{:.2},,,\n",
                i + 1,
                value + f64::from(i) * 0.1
            ));
            peaks.push_str(&format!(
                ",{well},SYBR,Unkn,R1881_1,Sample {},{other:.1},300\n",
                i + 1
            ));
        }
    }
    fs::write(
        folder.join(format!("{gene} -  Quantification Cq Results.csv")),
        cq,
    )
    .unwrap();
    fs::write(
        folder.join(format!("{gene} -  Melt Curve Peak Results.csv")),
        peaks,
    )
    .unwrap();
    // CFX's other exports are read through the Cq Results, never alone.
    fs::write(
        folder.join(format!("{gene} -  Quantification Summary.csv")),
        "x",
    )
    .unwrap();
}

async fn read(client: &Client, project: &str) -> GuidedAnalysis {
    client
        .call(Call::GuidedRead {
            project: project.to_owned(),
        })
        .await
        .unwrap()
}

fn status(analysis: &GuidedAnalysis, id: GuidedStepId) -> GuidedStatus {
    analysis.steps.iter().find(|s| s.id == id).unwrap().status
}

#[tokio::test]
async fn plates_swapped_another_target_targets_samples_and_wells() {
    let root = common::tempdir().unwrap();
    let exports = root.path().join("exports");
    fs::create_dir(&exports).unwrap();
    plate(&exports, "KLK3", 25.0, 82.6, Some((18.6, 86.2)));
    plate(&exports, "GAPDH", 18.2, 86.1, None);
    fs::write(exports.join("run.pcrd"), "not read").unwrap();
    let (client, _child) = daemon(root.path()).await;

    // Found by name and first lines; the run file set aside with how to export.
    let found: QpcrFound = client
        .call(Call::FindQpcr {
            folder: exports.to_string_lossy().into_owned(),
        })
        .await
        .unwrap();
    assert_eq!(found.exports.len(), 2, "{found:?}");
    assert!(
        found
            .exports
            .iter()
            .all(|e| e.layout == QpcrLayout::Cfx && e.melt.is_some())
    );
    assert_eq!(found.aside.len(), 1);
    assert!(found.aside[0].reason.contains("CFX Maestro"));

    let parent = root.path().join("analyses");
    fs::create_dir(&parent).unwrap();
    let project: String = client
        .call(Call::CreateQpcr {
            parent: parent.to_string_lossy().into_owned(),
            name: "LNCaP R1881 qPCR".into(),
            folder: exports.to_string_lossy().into_owned(),
        })
        .await
        .unwrap();
    let analysis = read(&client, &project).await;
    assert_eq!(analysis.kind, GuidedKind::Rtqpcr);
    let ids: Vec<_> = analysis.steps.iter().map(|s| s.id).collect();
    // Experiment design first, skipped in an analysis made from its
    // export (phase 5).
    assert!(analysis.design.as_ref().is_some_and(|d| d.skipped()));
    assert_eq!(
        ids,
        [
            GuidedStepId::Design,
            GuidedStepId::Plates,
            GuidedStepId::Targets,
            GuidedStepId::Samples,
            GuidedStepId::WellChecks,
            GuidedStepId::ReferenceGenes,
            GuidedStepId::CompareGroups,
            GuidedStepId::Report
        ]
    );
    // Linked, never copied, with each file's SHA-256: the exports and their melt peaks.
    let inputs: Vec<_> = analysis.inputs.iter().map(|i| i.file.as_str()).collect();
    assert_eq!(inputs.len(), 4, "{inputs:?}");
    assert!(
        analysis
            .inputs
            .iter()
            .all(|i| i.role == GuidedInputRole::PcrExport && i.sha256.len() == 64)
    );
    assert!(
        Path::new(&project)
            .join("data/KLK3 -  Quantification Cq Results.csv")
            .symlink_metadata()
            .unwrap()
            .file_type()
            .is_symlink()
    );
    let qpcr = analysis.qpcr.unwrap();
    assert_eq!(qpcr.plates.len(), 2);
    assert!(qpcr.plates.iter().all(|p| p.swap.is_some()));
    assert!(
        qpcr.plate_checks[0]
            .text
            .starts_with("Sample and Target look the wrong way round on all 2 plates")
    );
    let guesses: Vec<_> = qpcr
        .plates
        .iter()
        .map(|p| p.target_guess.clone().unwrap())
        .collect();
    assert_eq!(guesses, ["GAPDH", "KLK3"]);

    // Continue waits for the swap (Q1052).
    let refused = client
        .call::<GuidedQpcr>(Call::SaveQpcrPlates {
            project: project.clone(),
            revision: qpcr.revision,
            edits: QpcrEdits::default(),
            confirm: true,
        })
        .await
        .unwrap_err();
    assert!(
        format!("{refused:#}").contains("Swap Sample and Target"),
        "{refused:#}"
    );

    // Swapped, each plate's target as guessed.
    let answers: Vec<QpcrPlateAnswer> = qpcr
        .plates
        .iter()
        .map(|p| QpcrPlateAnswer {
            plate: p.id.clone(),
            swap: Some(true),
            target: p.target_guess.clone(),
        })
        .collect();
    let edits = QpcrEdits {
        plates: answers.clone(),
        ..QpcrEdits::default()
    };
    let qpcr: GuidedQpcr = client
        .call(Call::SaveQpcrPlates {
            project: project.clone(),
            revision: qpcr.revision,
            edits: edits.clone(),
            confirm: false,
        })
        .await
        .unwrap();
    let klk3 = qpcr
        .plates
        .iter()
        .find(|p| p.target_guess.as_deref() == Some("KLK3"))
        .unwrap();
    assert!(
        klk3.wells
            .iter()
            .filter(|w| w.role == QpcrRole::Sample)
            .all(|w| w.target == "KLK3")
    );
    assert_eq!(klk3.wells[0].sample, "Veh_1");
    // The three extra wells, pointed at by their count and melt, GAPDH guessed (Q1053).
    assert_eq!(qpcr.other_targets.len(), 1);
    let other = &qpcr.other_targets[0];
    assert_eq!(other.wells, ["D5", "D6", "D7"]);
    assert_eq!(other.guess.as_deref(), Some("GAPDH"));
    // A revision that isn't the latest is refused.
    assert!(
        client
            .call::<GuidedQpcr>(Call::SaveQpcrPlates {
                project: project.clone(),
                revision: qpcr.revision - 1,
                edits: edits.clone(),
                confirm: false,
            })
            .await
            .is_err()
    );

    // These Wells Are Another Target…, then Continue.
    let edits = QpcrEdits {
        plates: answers,
        wells: vec![QpcrWellEdit {
            plate: klk3.id.clone(),
            wells: vec!["D05".into(), "D6".into(), "D7".into()],
            sample: None,
            target: Some("KLK2".into()),
            role: None,
            quantity: None,
            another_target: true,
        }],
        ..QpcrEdits::default()
    };
    let qpcr: GuidedQpcr = client
        .call(Call::SaveQpcrPlates {
            project: project.clone(),
            revision: qpcr.revision,
            edits,
            confirm: true,
        })
        .await
        .unwrap();
    assert!(qpcr.other_targets.is_empty());
    let analysis = read(&client, &project).await;
    assert!(matches!(
        status(&analysis, GuidedStepId::Plates),
        GuidedStatus::Done | GuidedStatus::Warning
    ));
    let wells = fs::read_to_string(Path::new(&project).join(QPCR_WELLS)).unwrap();
    assert!(wells.starts_with("plate\tfile\tsheet\twell\tsample\ttarget\tholds\tquantity\tcq\t"));
    let d5 = wells.lines().find(|l| l.contains("\tD5\t")).unwrap();
    assert!(d5.contains("\tKLK2\t") && d5.contains("\tyes\t"), "{d5}");

    // Targets: KLK2 not used, GAPDH the reference; 100% stays a warning.
    let targets: Vec<QpcrTargetChoice> = qpcr
        .targets
        .iter()
        .map(|t| QpcrTargetChoice {
            target: t.target.clone(),
            kind: match t.target.as_str() {
                "KLK2" => QpcrTargetKind::NotUsed,
                _ => t.kind,
            },
            efficiency: QpcrEfficiency::Assumed,
        })
        .collect();
    assert_eq!(
        qpcr.targets
            .iter()
            .find(|t| t.target == "GAPDH")
            .unwrap()
            .kind,
        QpcrTargetKind::Reference
    );
    let qpcr: GuidedQpcr = client
        .call(Call::SaveQpcrTargets {
            project: project.clone(),
            revision: qpcr.revision,
            targets,
        })
        .await
        .unwrap();
    let analysis = read(&client, &project).await;
    assert_eq!(
        status(&analysis, GuidedStepId::Targets),
        GuidedStatus::Warning
    );

    // Your samples: what one sample is, the groups from the names.
    let mut samples = qpcr.samples.clone();
    assert_eq!(samples.group_factor.as_deref(), Some("group"));
    assert_eq!(samples.rows.len(), 3);
    samples.unit = Some(ImageSampleUnit::IndependentExperiment);
    let qpcr: GuidedQpcr = client
        .call(Call::SaveQpcrSamples {
            project: project.clone(),
            revision: qpcr.revision,
            samples,
        })
        .await
        .unwrap();
    assert!(Path::new(&project).join(QPCR_SAMPLE_GROUPS).is_file());

    // Replicates and blanks: the far well suggested, never left out by Sandhill.
    let checks = qpcr.checks.clone().unwrap();
    let far = checks
        .findings
        .iter()
        .find(|f| f.kind == QpcrFindingKind::FarFromAll && f.target == "KLK3")
        .expect("R1881_1's third well");
    assert!(far.suggest);
    assert_eq!(far.wells, ["C3"]);
    let qpcr: GuidedQpcr = client
        .call(Call::SaveQpcrWells {
            project: project.clone(),
            revision: qpcr.revision,
            left_out: vec![QpcrLeftOut {
                plate: far.plate.clone(),
                well: "C3".into(),
                reason: "More than 3 cycles from both of its partners.".into(),
            }],
            confirm: true,
        })
        .await
        .unwrap();
    let after = qpcr.checks.unwrap();
    assert!(
        !after
            .findings
            .iter()
            .any(|f| f.kind == QpcrFindingKind::FarFromAll && f.target == "KLK3")
    );
    let analysis = read(&client, &project).await;
    assert!(matches!(
        status(&analysis, GuidedStepId::WellChecks),
        GuidedStatus::Done | GuidedStatus::Warning
    ));
    let listed = fs::read_to_string(Path::new(&project).join(QPCR_WELL_CHECKS)).unwrap();
    assert!(listed.lines().count() > 1);
    let wells = fs::read_to_string(Path::new(&project).join(QPCR_WELLS)).unwrap();
    assert!(
        wells.lines().any(|l| l.contains("\tC3\t")
            && l.ends_with("More than 3 cycles from both of its partners."))
    );

    // Reference genes (phase 2): GAPDH alone, so the warning that stays
    // (Q1028); Continue writes each sample's relative expression.
    let qpcr: GuidedQpcr = client
        .call(Call::SaveQpcrReferences {
            project: project.clone(),
            revision: qpcr.revision,
            used: None,
            confirm: true,
        })
        .await
        .unwrap();
    let refs = qpcr.references.clone().unwrap();
    let genes: Vec<&str> = refs.genes.iter().map(|g| g.gene.as_str()).collect();
    assert_eq!(genes, ["GAPDH"]);
    assert!(refs.genes[0].used);
    assert!(
        refs.checks
            .iter()
            .any(|c| c.outcome == GuidedOutcome::Warning
                && c.text.starts_with("Only one reference gene, GAPDH")),
        "{:?}",
        refs.checks
    );
    assert!(
        qpcr_lasting_warnings(&qpcr)
            .iter()
            .any(|w| w.starts_with("Efficiency is taken as 100% for every target"))
    );
    let analysis = read(&client, &project).await;
    assert_eq!(
        status(&analysis, GuidedStepId::ReferenceGenes),
        GuidedStatus::Warning
    );
    // Worked by hand: Veh_1's KLK3 wells 25.00, 25.05, 25.10 and GAPDH's
    // 18.20, 18.25, 18.30: 18.25 − 25.05 = −6.8. R1881_1's KLK3 without
    // C3 (left out) is 26.025, its GAPDH (C3 kept there) 22.25: −3.775.
    let table = fs::read_to_string(Path::new(&project).join(QPCR_SAMPLES)).unwrap();
    assert!(table.starts_with(
        "sample\tgroup\tblock\ttarget\twells_with_cq\twells\tmean_cq\tefficiency\trelative_log2\treference_genes\n"
    ));
    let rows: Vec<Vec<&str>> = table
        .lines()
        .skip(1)
        .map(|l| l.split('\t').collect())
        .collect();
    let relative = |sample: &str| -> f64 {
        rows.iter()
            .find(|r| r[0] == sample && r[3] == "KLK3")
            .unwrap()[8]
            .parse()
            .unwrap()
    };
    assert!((relative("Veh_1") + 6.8).abs() < 1e-9);
    assert!((relative("Veh_2") + 6.8).abs() < 1e-9);
    assert!((relative("R1881_1") + 3.775).abs() < 1e-9);
    assert!(rows.iter().all(|r| r[3] != "GAPDH" && r[3] != "KLK2"));
    assert!(Path::new(&project).join(QPCR_REFERENCE_CQ).is_file());
    assert!(Path::new(&project).join(QPCR_STABILITY).is_file());
    // The only reference gene can't be unticked to go on.
    let refused = client
        .call::<GuidedQpcr>(Call::SaveQpcrReferences {
            project: project.clone(),
            revision: qpcr.revision,
            used: Some(Vec::new()),
            confirm: true,
        })
        .await
        .unwrap_err();
    assert!(
        refused
            .to_string()
            .contains("Tick at least one reference gene"),
        "{refused}"
    );

    // The report, written without running it: the plates' methods with
    // each machine and the blanks, the wells left out, the MIQE list with
    // the rows only the bench can answer left to fill in.
    let written: GuidedReportWritten = client
        .call(Call::GuidedReport {
            project: project.clone(),
            render: false,
        })
        .await
        .unwrap();
    let report = fs::read_to_string(Path::new(&project).join(&written.file)).unwrap();
    for part in [
        "## Reference genes",
        "Only one reference gene, GAPDH",
        "## The wells left out",
        "| Plate 2 | C3 | R1881_1 | KLK3 | 35.10 |",
        "## The MIQE list",
        "| Cq method |",
        "| RNA extraction, its quality and integrity (RIN or RQI, A260/280) | *To fill in by hand.* |",
        "Quantitative PCR was run on a Bio-Rad CFX.",
        "An RT-qPCR analysis made with Sandhill",
        "Amplification efficiency: 100% assumed for every target.",
        "One sample was an independent experiment",
        "Livak KJ and Schmittgen TD (2001)",
        "MIQE 2.0",
    ] {
        assert!(
            report.contains(part),
            "the report lacks {part:?}:\n{report}"
        );
    }
    assert!(
        report.contains("read.delim(\"results/qpcr/samples.tsv\""),
        "the per-sample table placed"
    );
    assert!(
        Path::new(&project)
            .join("scripts/00-whole-analysis.R")
            .is_file()
    );
    // The templates the scripts source hold RT-qPCR's tests and figures.
    let templates = fs::read_to_string(Path::new(&project).join(".sandhill/quick.R")).unwrap();
    assert!(templates.contains("sandhill_qpcr <- function(env)"));

    // A change to the plates puts the later steps out of date.
    let qpcr: GuidedQpcr = client
        .call(Call::ReadQpcr {
            project: project.clone(),
        })
        .await
        .unwrap();
    let mut edits = qpcr.edits.clone();
    edits.wells.clear();
    client
        .call::<GuidedQpcr>(Call::SaveQpcrPlates {
            project: project.clone(),
            revision: qpcr.revision,
            edits,
            confirm: false,
        })
        .await
        .unwrap();
    let analysis = read(&client, &project).await;
    assert_eq!(
        status(&analysis, GuidedStepId::Targets),
        GuidedStatus::OutOfDate
    );
    assert_eq!(
        status(&analysis, GuidedStepId::WellChecks),
        GuidedStatus::OutOfDate
    );
}

/// One CFX plate in the usual orientation (the gene in Target, the sample
/// in Sample), three wells a sample and gene: `samples` with each gene's
/// base Cq, moved by `later` cycles for the whole plate.
fn named_plate(folder: &Path, name: &str, samples: &[(&str, f64)], later: [(&str, f64); 2]) {
    let mut cq = String::from(
        ",Well,Fluor,Target,Content,Sample,Biological Set Name,Cq,Cq Mean,Cq Std. Dev,Starting Quantity (SQ)\n",
    );
    for (g, (gene, by)) in later.iter().enumerate() {
        let gene_base = if *gene == "GAPDH" { -7.0 } else { 0.0 };
        for (col, (sample, base)) in samples.iter().enumerate() {
            for row in 0..3u8 {
                let well = format!("{}{:02}", (b'A' + 3 * g as u8 + row) as char, col + 1);
                let value = base + gene_base + by + f64::from(row) * 0.02;
                cq.push_str(&format!(
                    ",{well},SYBR,{gene},Unkn-{},{sample},,{value:.2},,,\n",
                    col + 1
                ));
            }
        }
        cq.push_str(&format!(",G{:02},SYBR,{gene},NTC,,,NaN,,,\n", g + 1));
    }
    fs::write(
        folder.join(format!("{name} -  Quantification Cq Results.csv")),
        cq,
    )
    .unwrap();
}

/// A sample left out in Your samples whose name is then corrected on its
/// plate: R's numbers are of the others alone, before and after, as R's own
/// t-test has them (Juanjose, 2026-12-26).
#[tokio::test]
async fn a_sample_left_out_is_in_none_of_rs_numbers_under_another_name() {
    let root = common::tempdir().unwrap();
    let exports = root.path().join("exports");
    fs::create_dir(&exports).unwrap();
    let samples = [
        ("Veh_1", 28.0),
        ("Veh_2", 28.2),
        ("Veh_3", 28.1),
        ("R1881_1", 23.1),
        ("R1881_2", 23.3),
        ("R1881_3", 23.0),
        ("R1881_4", 27.0),
    ];
    // Another GAPDH in each sample, so that no two differ by the same.
    named_plate(
        &exports,
        "plate1",
        &samples,
        [("KLK3", 0.0), ("GAPDH", 0.0)],
    );
    let file = exports.join("plate1 -  Quantification Cq Results.csv");
    let uneven = fs::read_to_string(&file).unwrap().replace(
        "E02,SYBR,GAPDH,Unkn-2,Veh_2,,21.22",
        "E02,SYBR,GAPDH,Unkn-2,Veh_2,,21.58",
    );
    fs::write(&file, uneven.replace(",16.10,", ",16.40,")).unwrap();
    let (client, _child) = daemon(root.path()).await;
    let parent = root.path().join("analyses");
    fs::create_dir(&parent).unwrap();
    let project: String = client
        .call(Call::CreateQpcr {
            parent: parent.to_string_lossy().into_owned(),
            name: "One left out".into(),
            folder: exports.to_string_lossy().into_owned(),
        })
        .await
        .unwrap();
    let plates = async |edits: QpcrEdits| -> GuidedQpcr {
        let read = Call::ReadQpcr {
            project: project.clone(),
        };
        let qpcr: GuidedQpcr = client.call(read).await.unwrap();
        let call = Call::SaveQpcrPlates {
            project: project.clone(),
            revision: qpcr.revision,
            edits,
            confirm: true,
        };
        client.call(call).await.unwrap()
    };
    // Every step to Reference genes, whose table R reads.
    let settled = async |answer: fn(&mut ImageSample)| -> String {
        let read = Call::ReadQpcr {
            project: project.clone(),
        };
        let mut qpcr: GuidedQpcr = client.call(read).await.unwrap();
        let targets = qpcr.targets.iter().map(|t| QpcrTargetChoice {
            target: t.target.clone(),
            kind: t.kind,
            efficiency: QpcrEfficiency::Assumed,
        });
        let call = Call::SaveQpcrTargets {
            project: project.clone(),
            revision: qpcr.revision,
            targets: targets.collect(),
        };
        qpcr = client.call(call).await.unwrap();
        qpcr.samples.unit = Some(ImageSampleUnit::IndependentExperiment);
        qpcr.samples.rows.iter_mut().for_each(answer);
        let call = Call::SaveQpcrSamples {
            project: project.clone(),
            revision: qpcr.revision,
            samples: qpcr.samples,
        };
        qpcr = client.call(call).await.unwrap();
        let call = Call::SaveQpcrWells {
            project: project.clone(),
            revision: qpcr.revision,
            left_out: Vec::new(),
            confirm: true,
        };
        qpcr = client.call(call).await.unwrap();
        let call = Call::SaveQpcrReferences {
            project: project.clone(),
            revision: qpcr.revision,
            used: None,
            confirm: true,
        };
        let _: GuidedQpcr = client.call(call).await.unwrap();
        fs::read_to_string(Path::new(&project).join(QPCR_SAMPLES)).unwrap()
    };
    let edits = plates(QpcrEdits::default()).await.edits;
    let before = settled(|row| row.keep = row.sample != "R1881_4").await;
    let mut edits = edits;
    edits.wells.push(QpcrWellEdit {
        plate: format!("data/{}", file.file_name().unwrap().to_string_lossy()),
        wells: ["A7", "B7", "C7", "D7", "E7", "F7"]
            .map(String::from)
            .into(),
        sample: Some("R1881_5".into()),
        target: None,
        role: None,
        quantity: None,
        another_target: false,
    });
    plates(edits).await;
    let after = settled(|_| {}).await;
    assert!(
        !after.contains("R1881_5") && !after.contains("R1881_4"),
        "{after}"
    );
    assert_eq!(after, before);

    fs::write(root.path().join("samples.tsv"), &after).unwrap();
    let code = r#"
invisible(sandhill_quick(list(action = "load", file = "samples.tsv", name = "qpcr_samples")))
r <- sandhill_quick(list(action = "qpcr_compare", table = "qpcr_samples",
  settings = list(output = "folds", file = file.path(getwd(), "results", "folds.tsv"),
                  comparison = list(test = "automatic", reference = "Veh", pairs = list(), adjustment = "holm"),
                  group_levels = list("Veh", "R1881"))))
# The wells read again from the machine's own file, without R1881_4's.
wells <- read.csv(file.path("exports", "plate1 -  Quantification Cq Results.csv"))
wells <- wells[wells$Content != "NTC" & wells$Sample != "R1881_4", ]
cq <- tapply(as.numeric(wells$Cq), list(wells$Sample, wells$Target), mean)
doublings <- cq[, "GAPDH"] - cq[, "KLK3"]
own <- stats::t.test(doublings[c("R1881_1", "R1881_2", "R1881_3")], doublings[c("Veh_1", "Veh_2", "Veh_3")])
row <- r$facts$rows
stopifnot(nrow(row) == 1L, own$p.value > 0, abs(row$p - own$p.value) < 1e-9,
          abs(row$doublings - (own$estimate[[1L]] - own$estimate[[2L]])) < 1e-9,
          any(grepl("3 samples in each group", r$sentence, fixed = TRUE)) ||
          any(grepl("3 samples", unlist(lapply(r$checks, `[[`, "text")), fixed = TRUE)))
"#;
    crate::qpcr_r::run_r(root.path(), code, "one sample left out");
}

/// Q1161: KLK3 and GAPDH each on two plates, Veh_1 and R1881_1 on both,
/// plate 2 planted 0.4 cycles later for KLK3 and 0.2 for GAPDH. Your
/// plates ties them, says so, and writes calibration.tsv; switched off,
/// it says the difference stays in.
#[tokio::test]
async fn a_gene_on_two_plates_is_calibrated_by_the_samples_on_both() {
    let root = common::tempdir().unwrap();
    let exports = root.path().join("exports");
    fs::create_dir(&exports).unwrap();
    named_plate(
        &exports,
        "plate1",
        &[
            ("Veh_1", 28.0),
            ("Veh_2", 28.2),
            ("R1881_1", 23.1),
            ("R1881_2", 23.3),
        ],
        [("KLK3", 0.0), ("GAPDH", 0.0)],
    );
    named_plate(
        &exports,
        "plate2",
        &[
            ("Veh_1", 28.0),
            ("Veh_3", 28.1),
            ("R1881_1", 23.1),
            ("R1881_3", 23.2),
        ],
        [("KLK3", 0.4), ("GAPDH", 0.2)],
    );
    let (client, _child) = daemon(root.path()).await;
    let parent = root.path().join("analyses");
    fs::create_dir(&parent).unwrap();
    let project: String = client
        .call(Call::CreateQpcr {
            parent: parent.to_string_lossy().into_owned(),
            name: "Two plates".into(),
            folder: exports.to_string_lossy().into_owned(),
        })
        .await
        .unwrap();
    let qpcr: GuidedQpcr = client
        .call(Call::ReadQpcr {
            project: project.clone(),
        })
        .await
        .unwrap();
    let by: Vec<(&str, f64, usize)> = qpcr
        .calibration
        .iter()
        .map(|c| (c.target.as_str(), c.offset, c.shared.len()))
        .collect();
    assert_eq!(by.len(), 2, "{by:?}");
    let offset = |gene: &str| by.iter().find(|b| b.0 == gene).unwrap().1;
    assert!((offset("KLK3") - 0.4).abs() < 1e-6, "{by:?}");
    assert!((offset("GAPDH") - 0.2).abs() < 1e-6, "{by:?}");
    assert!(by.iter().all(|b| b.2 == 2));
    let said = |q: &GuidedQpcr, words: &str| q.plate_checks.iter().any(|c| c.text.contains(words));
    assert!(
        said(
            &qpcr,
            "Plate 2 runs later than plate 1 for KLK3, by 0.40 cycles, by the 2 samples on both: it is taken off plate 2's KLK3 wells"
        ),
        "{:?}",
        qpcr.plate_checks
    );
    assert!(said(&qpcr, "tied together by 2 samples on more than one"));
    // The samples run on both plates have 3 wells on each, as the others:
    // no uneven count is warned about (the test window found it did).
    assert!(
        !qpcr
            .plate_checks
            .iter()
            .any(|c| c.text.contains("the other samples have")),
        "{:?}",
        qpcr.plate_checks
    );
    // Your plates writes its tables when it is saved, as wells.tsv.
    let qpcr: GuidedQpcr = client
        .call(Call::SaveQpcrPlates {
            project: project.clone(),
            revision: qpcr.revision,
            edits: qpcr.edits.clone(),
            confirm: false,
        })
        .await
        .unwrap();
    let table = fs::read_to_string(Path::new(&project).join(QPCR_CALIBRATION)).unwrap();
    assert!(
        table.starts_with("target\tplate\ttied_to\tsample\t"),
        "{table}"
    );
    assert_eq!(table.lines().count(), 5, "{table}");
    assert!(
        table.lines().skip(1).all(|l| l.ends_with("\tyes")),
        "{table}"
    );

    // Switched off: the plates stay tied and shown, the difference stays in.
    let qpcr: GuidedQpcr = client
        .call(Call::SaveQpcrPlates {
            project: project.clone(),
            revision: qpcr.revision,
            edits: QpcrEdits {
                no_calibration: true,
                ..qpcr.edits.clone()
            },
            confirm: false,
        })
        .await
        .unwrap();
    assert_eq!(qpcr.calibration.len(), 2);
    assert!(said(
        &qpcr,
        "Calibrating between plates is off, so that difference stays in."
    ));
    let table = fs::read_to_string(Path::new(&project).join(QPCR_CALIBRATION)).unwrap();
    assert!(
        table.lines().skip(1).all(|l| l.ends_with("\tno")),
        "{table}"
    );
}

/// Phase 5 (Q1163): a CFX export with its Amplification Results beside it
/// keeps each well's raw curve as an RDES 1.0 table when Your plates
/// continues; a plate whose export has no curves says how to export them.
#[tokio::test]
async fn the_raw_curves_are_kept_as_an_rdes_table() {
    let root = common::tempdir().unwrap();
    let exports = root.path().join("exports");
    fs::create_dir(&exports).unwrap();
    named_plate(
        &exports,
        "plate1",
        &[("Veh_1", 28.0), ("R1881_1", 23.1)],
        [("KLK3", 0.0), ("GAPDH", 0.0)],
    );
    // Its curves: 40 cycles for every well the Cq Results name.
    let cq = fs::read_to_string(exports.join("plate1 -  Quantification Cq Results.csv")).unwrap();
    let wells: Vec<String> = cq
        .lines()
        .skip(1)
        .map(|l| l.split(',').nth(1).unwrap().to_string())
        .collect();
    let mut amp = String::from(",Cycle");
    for w in &wells {
        amp.push_str(&format!(
            ",{}",
            w.replace("A0", "A")
                .replace("B0", "B")
                .replace("C0", "C")
                .replace("D0", "D")
                .replace("E0", "E")
                .replace("F0", "F")
                .replace("G0", "G")
        ));
    }
    amp.push('\n');
    for cycle in 1..=40 {
        amp.push_str(&format!(",{cycle}"));
        for (i, _) in wells.iter().enumerate() {
            amp.push_str(&format!(
                ",{:.2}",
                100.0 + f64::from(cycle) * (1.0 + i as f64 * 0.01)
            ));
        }
        amp.push('\n');
    }
    fs::write(
        exports.join("plate1 -  Quantification Amplification Results_SYBR.csv"),
        amp,
    )
    .unwrap();
    named_plate(
        &exports,
        "plate2",
        &[("Veh_2", 28.1), ("R1881_2", 23.2)],
        [("KLK3", 0.0), ("GAPDH", 0.0)],
    );
    let (client, _child) = daemon(root.path()).await;
    let parent = root.path().join("analyses");
    fs::create_dir(&parent).unwrap();
    let project: String = client
        .call(Call::CreateQpcr {
            parent: parent.to_string_lossy().into_owned(),
            name: "Curves".into(),
            folder: exports.to_string_lossy().into_owned(),
        })
        .await
        .unwrap();
    let analysis = read(&client, &project).await;
    assert_eq!(analysis.inputs.len(), 3, "the curves file is linked too");
    let qpcr: GuidedQpcr = client
        .call(Call::ReadQpcr {
            project: project.clone(),
        })
        .await
        .unwrap();
    let qpcr: GuidedQpcr = client
        .call(Call::SaveQpcrPlates {
            project: project.clone(),
            revision: qpcr.revision,
            edits: qpcr.edits.clone(),
            confirm: true,
        })
        .await
        .unwrap();
    assert_eq!(qpcr.raw_curves.len(), 2);
    let kept = qpcr.raw_curves.iter().find(|c| c.file.is_some()).unwrap();
    assert_eq!((kept.wells, kept.cycles), (14, 40), "{kept:?}");
    let table =
        fs::read_to_string(Path::new(&project).join(kept.file.as_deref().unwrap())).unwrap();
    let mut lines = table.lines();
    let header = lines.next().unwrap();
    assert!(
        header.starts_with("Well\tSample\tSample Type\tTarget\tTarget Type\tDye\tCq\t1\t2\t3\t")
    );
    assert!(header.ends_with("\t40"));
    let first: Vec<&str> = lines.next().unwrap().split('\t').collect();
    assert_eq!(
        &first[..7],
        ["A1", "Veh_1", "unkn", "KLK3", "toi", "SYBR", "28"]
    );
    assert_eq!(first.len(), 47);
    assert!(
        table
            .lines()
            .any(|l| l.starts_with("G1\t\tntc\tKLK3\ttoi\tSYBR\t\t")),
        "{table}"
    );
    assert!(
        table.lines().any(|l| l.contains("\tGAPDH\tref\t")),
        "{table}"
    );
    let said = |words: &str| qpcr.plate_checks.iter().any(|c| c.text.contains(words));
    assert!(
        said("The raw curves of 14 wells, 40 cycles each, are kept as an RDES table"),
        "{:?}",
        qpcr.plate_checks
    );
    assert!(said("has no raw curves in its export"));

    // Plate 2's curves are exported afterwards, as that line says to:
    // Read Again links them and writes their table.
    let mut later = String::from(",Cycle,A1,A2,G1");
    later.push('\n');
    for cycle in 1..=40 {
        later.push_str(&format!(",{cycle},{0},{0},100\n", 100 + cycle));
    }
    fs::write(
        exports.join("plate2 -  Quantification Amplification Results_SYBR.csv"),
        later,
    )
    .unwrap();
    let qpcr: GuidedQpcr = client
        .call(Call::ReadQpcr {
            project: project.clone(),
        })
        .await
        .unwrap();
    assert!(
        qpcr.raw_curves.iter().all(|c| c.file.is_some()),
        "{:?}",
        qpcr.raw_curves
    );
    assert_eq!(read(&client, &project).await.inputs.len(), 4);
    assert!(
        Path::new(&project)
            .join("results/qpcr/raw-curves-plate-2.rdes.tsv")
            .is_file()
    );
}
