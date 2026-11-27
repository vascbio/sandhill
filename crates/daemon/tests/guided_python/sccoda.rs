//! The real composition sampler, using only an explicitly supplied disposable pin.

use super::{OFFLINE, PIN, TestDaemon, common, phase_four::assign, pinned_python};
use sandhill_proto::{
    Call, GuidedLanguage, GuidedReportWritten, GuidedScCodaState, GuidedStatus, GuidedStepId,
    QuickRequest, SC_PYTHON_NAMED, ScPythonCompareSettings,
};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

#[tokio::test]
async fn sccoda_tests_kang_shares_offline_and_repeats_with_the_same_seed() {
    let Some(prefix) = std::env::var_os("SANDHILL_SCCODA_TEST_PREFIX").map(PathBuf::from) else {
        eprintln!(
            "skipping scCODA: set SANDHILL_SCCODA_TEST_PREFIX to a separate {PIN} with the add-on"
        );
        return;
    };
    let Some(python) = pinned_python() else {
        return;
    };
    let copy = prefix.join("bin/python");
    assert_eq!(prefix.file_name().unwrap(), PIN);
    assert_ne!(copy.canonicalize().unwrap(), python.canonicalize().unwrap());
    let Some(filtered) = std::env::var_os("SANDHILL_KANG2018_FILTERED")
        .map(PathBuf::from)
        .filter(|dir| dir.is_dir())
    else {
        eprintln!("skipping scCODA Kang 2018: no local SANDHILL_KANG2018_FILTERED");
        return;
    };
    let Some(parity) = std::env::var_os("SANDHILL_SCCODA_KANG")
        .map(PathBuf::from)
        .filter(|dir| {
            ["cells.tsv", "genes.tsv", "matrix.mtx"]
                .iter()
                .all(|file| dir.join(file).is_file())
        })
    else {
        eprintln!(
            "skipping scCODA Kang 2018: set SANDHILL_SCCODA_KANG to the phase 4 matched counts"
        );
        return;
    };

    let dir = common::tempdir_in(prefix.parent().unwrap().parent().unwrap()).unwrap();
    let mut daemon = TestDaemon::open(dir.path(), Some(&copy)).await;
    // A filesystem copy keeps the original kernelspec's absolute command.
    // Register the copy's interpreter only in this test daemon's home.
    daemon.add_kernel(
        PIN,
        [
            copy.to_str().unwrap(),
            "-m",
            "ipykernel_launcher",
            "-f",
            "{connection_file}",
        ]
        .map(str::to_owned)
        .to_vec(),
        json!({}),
    );
    let ready = daemon.ready(None).await;
    if ready.pinned.sccoda == GuidedScCodaState::NotInstalled {
        eprintln!("skipping scCODA: the disposable {PIN} needs the tested add-on packages");
        return;
    }
    assert_eq!(
        ready.pinned.sccoda,
        GuidedScCodaState::Ready,
        "pin state {:?}, kernel {:?}, problems {:?}",
        ready.pinned.state,
        ready.pinned.kernel,
        ready.pinned.problems
    );
    let kernel = ready.pinned.kernel.unwrap();
    let mut inputs: Vec<_> = fs::read_dir(filtered)
        .unwrap()
        .filter_map(|entry| {
            let folder = entry.ok()?.path().join("filtered_feature_bc_matrix");
            folder.is_dir().then_some(folder)
        })
        .collect();
    inputs.sort_unstable();
    assert_eq!(inputs.len(), 16);
    let project = daemon
        .create(
            dir.path(),
            "Kang 2018 shares",
            GuidedLanguage::Python,
            &inputs,
        )
        .await
        .unwrap();
    let session = daemon.start(kernel, &project).await;
    daemon.execute(&session, OFFLINE).await;
    let source = serde_json::to_string(&parity).unwrap();
    daemon
        .execute(
            &session,
            &format!(
                "parity = {source}\n{}",
                include_str!("../fixtures/guided_compare_kang_parity.py"),
            ),
        )
        .await;
    let mut samples = daemon.samples(&project).await;
    assign(&mut samples);
    let mut singleton = samples.clone();
    let keep = singleton
        .iter()
        .position(|sample| sample.condition.as_deref() == Some("stimulated"))
        .unwrap();
    for (i, sample) in singleton.iter_mut().enumerate() {
        if i != keep && sample.condition.as_deref() == Some("stimulated") {
            sample.condition = None;
        }
    }
    let pair = ["control", "stimulated"];
    let shares_only = daemon.compare(&project, &session, &singleton, &pair).await;
    assert_eq!(shares_only.facts["status"], "shares_only");
    assert_eq!(shares_only.facts["sccoda"]["status"], "too_few_samples");
    assert_eq!(shares_only.facts["shares_tested"], false);
    let mut one = singleton;
    for sample in &mut one {
        sample.condition = Some("control".into());
    }
    let skipped = daemon.compare(&project, &session, &one, &["control"]).await;
    assert_eq!(skipped.facts["sccoda"]["status"], "one_condition");
    assert!(skipped.figures.is_empty());

    let request = QuickRequest::ScComparePython {
        input: SC_PYTHON_NAMED.into(),
        samples,
        conditions: pair.map(str::to_owned).to_vec(),
        // The composition test uses all cells and samples, including
        // sizes below the separate gene test's per-type minimum.
        settings: ScPythonCompareSettings {
            min_cells: 1500,
            ..Default::default()
        },
        directory: "results/pseudobulk".into(),
    };
    let compare =
        |request| daemon.analysis_step(&project, &session, GuidedStepId::Compare, request);
    let first = compare(request.clone()).await;
    let coda = &first.facts["sccoda"];
    assert_eq!(coda["status"], "tested", "{coda}");
    assert_eq!(coda["seed"], 42);
    assert_eq!(first.facts["shares_tested"], true);
    assert_eq!(coda["skipped"], json!([]));
    let file = coda["file"].as_str().unwrap();
    let csv = fs::read_to_string(Path::new(&project).join(file)).unwrap();
    let mut lines = csv.lines();
    assert_eq!(
        lines.next(),
        Some("cell_type,higher,lower,reference,outcome,log2_fold_change")
    );
    assert_eq!(lines.count(), 7);
    let outcomes = coda["rows"].as_array().unwrap();
    assert_eq!(outcomes.len(), 7);
    assert!(outcomes.iter().all(|row| row["higher"] == "stimulated"
        && row["lower"] == "control"
        && row["reference"] == "Dendritic cells"));
    assert!(
        outcomes
            .iter()
            .any(|row| row["cell_type"] == "Dendritic cells"
                && row["outcome"] == "reference"
                && row["log2_fold_change"].is_null())
    );
    assert!(
        outcomes
            .iter()
            .any(|row| row["cell_type"] == "CD14+ Monocytes"
                && row["outcome"] == "no_credible_change")
    );
    eprintln!("Kang 2018 scCODA, 8 samples per condition: {coda}");

    let repeated = compare(request.clone()).await;
    assert_eq!(repeated.facts["sccoda"], *coda);
    assert_eq!(
        fs::read_to_string(Path::new(&project).join(file)).unwrap(),
        csv
    );
    daemon
        .execute(&session, "assert not network_attempts, network_attempts")
        .await;

    let mut analysis = daemon.analysis(&project).await;
    let performed = analysis
        .steps
        .iter_mut()
        .find(|step| step.id == GuidedStepId::Compare)
        .unwrap();
    performed.status = GuidedStatus::Done;
    performed.requests = vec![request];
    performed.facts = first.facts;
    let _: Value = daemon
        .call(Call::GuidedSave {
            project: project.clone(),
            analysis,
        })
        .await
        .unwrap();
    let report: GuidedReportWritten = daemon
        .call(Call::GuidedReport {
            project: project.clone(),
            render: false,
        })
        .await
        .unwrap();
    let report = fs::read_to_string(Path::new(&project).join(report.file)).unwrap();
    assert!(report.contains("Changes in cell type shares"));
    assert!(report.contains("results/pseudobulk/shares.csv"));
    assert!(report.contains("scCODA model in pertpy 1.4.0"));
}
