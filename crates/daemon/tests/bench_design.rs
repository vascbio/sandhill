//! Experiment design for Western blot and RT-qPCR through the daemon's own
//! requests (phase 5 of `docs/design/western-qpcr-plan.md`, Q1158–Q1164):
//! a plan made before the bench, its answers and suggestions, Make the
//! sheet's files, and the export added to the plan afterwards. The study
//! is the drawings' made-up LNCaP one, human only. No kernel runs: none of
//! this needs R, Python or a server. The PDF is checked when Quarto 1.4 or
//! later is there, else the line saying why.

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
    if let Some(quarto) =
        sandhill_daemon::preview::find_quarto(&sandhill_daemon::kernelspecs::Search::from_env())
    {
        command.env("QUARTO_PATH", quarto);
    }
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

async fn read(client: &Client, project: &str) -> GuidedAnalysis {
    client
        .call(Call::GuidedRead {
            project: project.to_owned(),
        })
        .await
        .unwrap()
}

fn status(analysis: &GuidedAnalysis, id: GuidedStepId) -> GuidedStatus {
    analysis
        .steps
        .iter()
        .find(|step| step.id == id)
        .unwrap()
        .status
}

fn groups() -> Vec<DesignGroup> {
    vec![
        DesignGroup::new("Veh", 3),
        DesignGroup::new("R1881", 3),
        DesignGroup::new("Enza", 3),
    ]
}

/// Two genes of interest and two reference genes on 96 wells: two plates.
fn qpcr_answers() -> DesignAnswers {
    DesignAnswers {
        organism: Some(DesignOrganism::Human),
        groups: groups(),
        qpcr: Some(QpcrPlan {
            genes: vec!["KLK3".into(), "TMPRSS2".into()],
            references: vec!["GAPDH".into(), "TBP".into()],
            plate: Some(96),
            chemistry: Some(QpcrChemistry::Dye),
            efficiency: Some(QpcrPlanEfficiency::NotMeasured),
        }),
        ..DesignAnswers::first_for(GuidedKind::Rtqpcr)
    }
}

/// A CFX Cq export of the planned plate `plate`, every well named as the
/// layout says (`named`) or with no sample at all, as a run started
/// without a set-up file writes it.
pub fn cfx_from_layout(folder: &Path, layout: &str, plate: u32, named: bool) {
    let mut cq = String::from(
        ",Well,Fluor,Target,Content,Sample,Biological Set Name,Cq,Cq Mean,Cq Std. Dev,Starting Quantity (SQ)\n",
    );
    for line in layout.lines().skip(1) {
        let cells: Vec<&str> = line.split('\t').collect();
        if cells[0] != plate.to_string() {
            continue;
        }
        let (well, holds, sample, target) = (cells[1], cells[2], cells[3], cells[4]);
        let row = well.as_bytes()[0];
        let col: u32 = well[1..].parse().unwrap();
        let (content, value) = match holds {
            "ntc" => ("NTC".to_string(), "NaN".to_string()),
            "no-rt" => ("NRT".to_string(), "NaN".to_string()),
            _ => (
                format!("Unkn-{col:02}"),
                format!(
                    "{:.2}",
                    24.0 + f64::from(row - b'A') * 0.03 + f64::from(col) * 0.1
                ),
            ),
        };
        let (target, sample) = if named { (target, sample) } else { ("", "") };
        cq.push_str(&format!(
            ",{}{:02},SYBR,{target},{content},{sample},,{value},,,\n",
            char::from(row),
            col
        ));
    }
    fs::write(
        folder.join(format!("plate{plate} -  Quantification Cq Results.csv")),
        cq,
    )
    .unwrap();
}

#[tokio::test]
async fn an_rt_qpcr_plan_writes_its_plate_layout_and_takes_the_export_later() {
    let root = common::tempdir().unwrap();
    let (client, _child) = daemon(root.path()).await;
    let parent = root.path().join("analyses");
    fs::create_dir(&parent).unwrap();
    let folder: String = client
        .call(Call::GuidedCreatePlan {
            kind: GuidedKind::Rtqpcr,
            parent: parent.to_string_lossy().into_owned(),
            name: "LNCaP R1881 qPCR".into(),
        })
        .await
        .unwrap();
    let project = Path::new(&folder);
    assert!(project.join("design").is_dir());
    let analysis = read(&client, &folder).await;
    assert!(analysis.has_design());
    assert!(analysis.waits_for_bench_data() && !analysis.waits_for_reads());
    let order: Vec<GuidedStepId> = analysis.steps.iter().map(|s| s.id).collect();
    assert_eq!(
        order,
        [
            GuidedStepId::Design,
            GuidedStepId::Plates,
            GuidedStepId::Targets,
            GuidedStepId::Samples,
            GuidedStepId::WellChecks,
            GuidedStepId::ReferenceGenes,
            GuidedStepId::CompareGroups,
            GuidedStepId::Report,
        ]
    );
    let first = analysis.design.as_ref().unwrap().answers.clone().unwrap();
    assert_eq!(first.kind, GuidedKind::Rtqpcr);
    assert!(first.qpcr.is_some() && first.blot.is_none());

    let advice: DesignAdvice = client
        .call(Call::GuidedDesignSave {
            project: folder.clone(),
            answers: qpcr_answers(),
        })
        .await
        .unwrap();
    assert!(advice.complete);
    assert_eq!(
        advice.summary,
        "3 wells per sample and gene · NTC and No-RT for every gene · each gene’s samples on one plate: 2 plates, efficiency assumed 100%"
    );
    let sheet: DesignSheet = client
        .call(Call::GuidedDesignSheet {
            project: folder.clone(),
        })
        .await
        .unwrap();
    assert_eq!(sheet.files, [PLATE_LAYOUT, BENCH_SAMPLES, DESIGN_SUMMARY]);
    match &sheet.pdf {
        Some(pdf) => {
            assert_eq!(pdf, PLATE_LAYOUT_PDF);
            assert!(project.join(pdf).is_file());
        }
        None => assert!(sheet.note.as_deref().is_some_and(|n| n.contains("Quarto"))),
    }
    // The .qmd the PDF was made from is gone either way.
    assert!(!project.join("design/plate-layout.qmd").exists());
    let layout = fs::read_to_string(project.join(PLATE_LAYOUT)).unwrap();
    assert!(layout.starts_with(
        "plate\twell\tholds\tsample\ttarget\tquantity\n1\tA1\tsample\tVeh_1\tKLK3\t\n"
    ));
    assert_eq!(
        fs::read_to_string(project.join(BENCH_SAMPLES))
            .unwrap()
            .lines()
            .nth(4),
        Some("R1881_1\tR1881\t")
    );
    let analysis = read(&client, &folder).await;
    assert_eq!(status(&analysis, GuidedStepId::Design), GuidedStatus::Done);
    let design = analysis
        .steps
        .iter()
        .find(|s| s.id == GuidedStepId::Design)
        .unwrap();
    assert!(
        design.methods.as_deref().unwrap().starts_with("The experiment was planned in Sandhill before the plates, with suggestions checked against published sources on 9 December 2026: 9 samples in 3 groups (Veh 3, R1881 3, Enza 3); 2 genes of interest and 2 reference genes on 2 plates of 96 wells"),
        "{:?}",
        design.methods
    );

    // The plates ran; their exports are added to the plan.
    let exports = root.path().join("exports");
    fs::create_dir(&exports).unwrap();
    cfx_from_layout(&exports, &layout, 1, true);
    cfx_from_layout(&exports, &layout, 2, true);
    let qpcr: GuidedQpcr = client
        .call(Call::AddQpcrExports {
            project: folder.clone(),
            folder: exports.to_string_lossy().into_owned(),
        })
        .await
        .unwrap();
    assert_eq!(qpcr.plates.len(), 2);
    assert_eq!(qpcr.targets.len(), 4);
    let analysis = read(&client, &folder).await;
    assert!(!analysis.waits_for_bench_data());
    assert_eq!(analysis.inputs.len(), 2);
    assert_eq!(status(&analysis, GuidedStepId::Design), GuidedStatus::Done);
    // Once is enough.
    let again = client
        .call::<GuidedQpcr>(Call::AddQpcrExports {
            project: folder.clone(),
            folder: exports.to_string_lossy().into_owned(),
        })
        .await
        .unwrap_err();
    assert!(format!("{again:#}").contains("already has its exports"));
}

#[tokio::test]
async fn a_western_blot_plan_writes_its_loading_order() {
    let root = common::tempdir().unwrap();
    let (client, _child) = daemon(root.path()).await;
    let parent = root.path().join("analyses");
    fs::create_dir(&parent).unwrap();
    let folder: String = client
        .call(Call::GuidedCreatePlan {
            kind: GuidedKind::WesternBlot,
            parent: parent.to_string_lossy().into_owned(),
            name: "LNCaP R1881 blots".into(),
        })
        .await
        .unwrap();
    let project = Path::new(&folder);
    let analysis = read(&client, &folder).await;
    assert_eq!(analysis.steps[0].id, GuidedStepId::Design);
    assert_eq!(analysis.steps[1].id, GuidedStepId::Blots);
    assert!(analysis.blots.is_some() && analysis.waits_for_bench_data());
    // Q1158: the series is ticked at first.
    let first = analysis.design.as_ref().unwrap().answers.clone().unwrap();
    assert!(first.blot.as_ref().unwrap().series);
    let answers = DesignAnswers {
        samples: Some(DesignSamples::Cells),
        organism: Some(DesignOrganism::Human),
        groups: groups(),
        blot: Some(BlotPlan {
            protein: "PSA".into(),
            imager: Some(BlotImager::Fluorescence),
            control: Some(BlotControl::TotalProtein),
            lanes: Some(15),
            ..first.blot.clone().unwrap()
        }),
        ..first
    };
    let advice: DesignAdvice = client
        .call(Call::GuidedDesignSave {
            project: folder.clone(),
            answers,
        })
        .await
        .unwrap();
    assert_eq!(
        advice.summary,
        "Total-protein stain · a dilution series, 40 to 2.5 µg · 20 µg a lane · 3 experiments, every group on the gel · the imager’s 16-bit file"
    );
    let sheet: DesignSheet = client
        .call(Call::GuidedDesignSheet {
            project: folder.clone(),
        })
        .await
        .unwrap();
    assert_eq!(sheet.files[0], LOADING_ORDER);
    let order = fs::read_to_string(project.join(LOADING_ORDER)).unwrap();
    let lines: Vec<&str> = order.lines().collect();
    assert_eq!(lines.len(), 16);
    assert_eq!(lines[3], "1\t3\tsample\tR1881_1\tR1881\t1\t20");
    assert_eq!(lines[11], "1\t11\tseries\tPool\t\t\t40");
    assert!(!project.join("design/loading-order.qmd").exists());
    let samples = fs::read_to_string(project.join(BENCH_SAMPLES)).unwrap();
    assert_eq!(samples.lines().nth(2), Some("Veh_2\tVeh\t2"));
}

#[tokio::test]
async fn an_rt_qpcr_analysis_made_from_its_export_skips_the_design() {
    let root = common::tempdir().unwrap();
    let (client, _child) = daemon(root.path()).await;
    let exports = root.path().join("exports");
    fs::create_dir(&exports).unwrap();
    let layout = "plate\twell\tholds\tsample\ttarget\tquantity\n1\tA1\tsample\tVeh_1\tKLK3\t\n1\tB1\tsample\tVeh_1\tKLK3\t\n1\tA2\tsample\tR1881_1\tKLK3\t\n1\tB2\tsample\tR1881_1\tKLK3\t\n";
    cfx_from_layout(&exports, layout, 1, true);
    let parent = root.path().join("analyses");
    fs::create_dir(&parent).unwrap();
    let folder: String = client
        .call(Call::CreateQpcr {
            parent: parent.to_string_lossy().into_owned(),
            name: "From the export".into(),
            folder: exports.to_string_lossy().into_owned(),
        })
        .await
        .unwrap();
    let analysis = read(&client, &folder).await;
    assert_eq!(analysis.steps[0].id, GuidedStepId::Design);
    assert!(analysis.design.as_ref().unwrap().skipped());
    assert!(!analysis.waits_for_bench_data());
}

/// The phase 5 gate (Q1164): a plate layout written by Experiment design,
/// the plates run without a set-up file so the export names no well, and
/// every well read back as planned, well for well; one well the plan
/// leaves empty but with a Cq is marked, and a well named differently in
/// the export keeps the export's name and is marked too.
#[tokio::test]
async fn the_plate_layout_is_read_back_well_for_well() {
    let root = common::tempdir().unwrap();
    let (client, _child) = daemon(root.path()).await;
    let parent = root.path().join("analyses");
    fs::create_dir(&parent).unwrap();
    let folder: String = client
        .call(Call::GuidedCreatePlan {
            kind: GuidedKind::Rtqpcr,
            parent: parent.to_string_lossy().into_owned(),
            name: "Read back".into(),
        })
        .await
        .unwrap();
    let project = Path::new(&folder);
    client
        .call::<DesignAdvice>(Call::GuidedDesignSave {
            project: folder.clone(),
            answers: qpcr_answers(),
        })
        .await
        .unwrap();
    client
        .call::<DesignSheet>(Call::GuidedDesignSheet {
            project: folder.clone(),
        })
        .await
        .unwrap();
    let layout = fs::read_to_string(project.join(PLATE_LAYOUT)).unwrap();

    // Two exports named only by their plate, with no sample or target in
    // any well, as a CFX run started without a set-up file writes them.
    let exports = root.path().join("exports");
    fs::create_dir(&exports).unwrap();
    cfx_from_layout(&exports, &layout, 2, false);
    cfx_from_layout(&exports, &layout, 1, false);
    // Plate 1's C10 was filled at the bench though the plan leaves it empty.
    let first = exports.join("plate1 -  Quantification Cq Results.csv");
    let mut text = fs::read_to_string(&first).unwrap();
    text.push_str(",C10,SYBR,,Unkn-10,,,31.42,,,\n");
    fs::write(&first, text).unwrap();
    let qpcr: GuidedQpcr = client
        .call(Call::AddQpcrExports {
            project: folder.clone(),
            folder: exports.to_string_lossy().into_owned(),
        })
        .await
        .unwrap();
    assert_eq!(qpcr.plates.len(), 2);
    assert_eq!(qpcr.from_plan.len(), 2, "{:?}", qpcr.from_plan);
    let planned: Vec<PlannedWell> = layout
        .lines()
        .skip(1)
        .map(|l| {
            let c: Vec<&str> = l.split('\t').collect();
            let holds = match c[2] {
                "ntc" => QpcrRole::Ntc,
                "no-rt" => QpcrRole::NoRt,
                "standard" => QpcrRole::Standard,
                _ => QpcrRole::Sample,
            };
            PlannedWell {
                plate: c[0].parse().unwrap(),
                well: c[1].into(),
                holds,
                sample: c[3].into(),
                target: c[4].into(),
                quantity: c[5].parse().ok(),
            }
        })
        .collect();
    let mut compared = 0;
    for (id, number) in &qpcr.from_plan {
        let plate = qpcr.plates.iter().find(|p| &p.id == id).unwrap();
        // The file names the plate: plate2's export is planned plate 2.
        assert!(
            plate.file.contains(&format!("plate{number} ")),
            "{} as {number}",
            plate.file
        );
        for p in planned.iter().filter(|p| p.plate == *number) {
            let well = plate
                .wells
                .iter()
                .find(|w| w.well == p.well)
                .unwrap_or_else(|| panic!("plate {number} has no {}", p.well));
            assert_eq!(
                (well.role, well.sample.as_str(), well.target.as_str()),
                (p.holds, p.sample.as_str(), p.target.as_str()),
                "plate {number}, well {}",
                p.well
            );
            compared += 1;
        }
    }
    assert_eq!(compared, planned.len());
    assert_eq!(qpcr.plan_differs.len(), 1, "{:?}", qpcr.plan_differs);
    assert_eq!(qpcr.plan_differs[0].well, "C10");
    let said = |words: &str| qpcr.plate_checks.iter().any(|c| c.text.contains(words));
    assert!(
        said("the plan leaves it empty, but the machine read a Cq of 31.42"),
        "{:?}",
        qpcr.plate_checks
    );
    assert!(said(
        "The export names no samples, as is common: every other well took its sample and target from the plate layout."
    ));
    assert!(said(
        "Every planned well has a Cq except the NTC and No-RT wells, as planned."
    ));
    assert!(qpcr.waiting.is_empty(), "{:?}", qpcr.waiting);
    assert_eq!(qpcr.targets.len(), 4);

    // A well the export names differently keeps the export's name.
    let second = exports.join("plate2 -  Quantification Cq Results.csv");
    let named = fs::read_to_string(&second)
        .unwrap()
        .replacen(",A01,SYBR,,", ",A01,SYBR,GAPDH,", 1)
        .replacen("Unkn-01,,", "Unkn-01,Enza_9,", 1);
    fs::write(&second, named).unwrap();
    let qpcr: GuidedQpcr = client
        .call(Call::ReadQpcr {
            project: folder.clone(),
        })
        .await
        .unwrap();
    let plate2 = qpcr
        .from_plan
        .iter()
        .find(|(_, n)| *n == 2)
        .map(|(id, _)| id.clone())
        .unwrap();
    let a1 = qpcr
        .plates
        .iter()
        .find(|p| p.id == plate2)
        .unwrap()
        .wells
        .iter()
        .find(|w| w.well == "A1")
        .unwrap();
    assert_eq!(a1.sample, "Enza_9");
    assert!(
        qpcr.plan_differs.iter().any(|d| d.well == "A1"
            && d.text
                .contains("the export says Enza_9 for GAPDH, the plan Veh_1 for GAPDH")),
        "{:?}",
        qpcr.plan_differs
    );
}
