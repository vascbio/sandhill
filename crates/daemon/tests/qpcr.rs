//! The RT-qPCR Guide through the daemon's own requests
//! (`docs/design/western-qpcr-plan.md`, phase 1): exports found and
//! linked, Your plates with Sample and Target the wrong way round (Q1044,
//! Q1052), wells of another target (Q1053), Targets, Your samples, and
//! Replicates and blanks with a well left out. The exports are made up by
//! the test, in a CFX's layout, and carry no species. No kernel runs: no
//! step of phase 1 needs R.

mod common;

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
    assert_eq!(
        ids,
        [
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
