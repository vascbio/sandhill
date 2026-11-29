use super::*;
use crate::quick::reads::reference::tests::tool;
use crate::quick::reads::{create, find, samples};
use crate::quick::test_common::tempdir;
use sandhill_proto::{
    GuidedInputRole, GuidedLanguage, ReadsKit, ReadsOptions, ReadsOrganism, ReadsReferenceInput,
    ReadsReferenceRole, ReadsSelection, ReadsToolsState,
};

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/fixtures/cells");

#[test]
fn a_custom_cell_reference_builds_with_real_tools_in_the_chosen_folder() {
    let Some((simpleaf, piscem, alevin)) = tool("simpleaf")
        .zip(tool("piscem"))
        .zip(tool("alevin-fry"))
        .map(|((simpleaf, piscem), alevin)| (simpleaf, piscem, alevin))
    else {
        eprintln!(
            "skipping the custom single-cell index: simpleaf, piscem and alevin-fry are needed"
        );
        return;
    };
    let tmp = tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let fixture = Path::new(FIXTURE);
    let reference_input = ReadsReferenceInput::Files {
        name: "Made-up species".into(),
        genome: Some(fixture.join("genome.fa").to_string_lossy().into_owned()),
        annotation: fixture.join("genes.gtf").to_string_lossy().into_owned(),
        transcripts: None,
    };
    let checked = reference::inspect_files(&reference_input, true);
    assert!(checked.problems.is_empty(), "{checked:?}");
    assert_eq!(checked.genes, Some(12));
    let mut found = find::find(&fixture.join("fastq"), true).unwrap();
    found.samples.truncate(1);
    let project = create(
        root.to_str().unwrap(),
        "A custom cell study",
        ReadsSelection {
            organism: ReadsOrganism::Other,
            samples: found.samples,
            sample_sheet: None,
            reference: Some(reference_input),
        },
        Some(GuidedLanguage::Python),
    )
    .unwrap();
    let analysis = guided::read(&project).unwrap();
    let record = root.join("installs.tsv");
    let folder = root.join("Selected reference folder");
    reference::set_root(&record, folder.to_str()).unwrap();
    let mut plan = plan::prepare(&project, &analysis, &record, None, false).unwrap();
    assert_eq!(
        plan.reference.reference.index,
        sandhill_proto::ReadsIndex::SingleCell
    );
    assert_eq!(plan.reference.reference.organism_name(), "Made-up species");
    assert_eq!(plan.reference.download_bytes, 0);
    assert!(plan.reference.copy_bytes > 0);
    // The synthetic genome needs only a fraction of the real-genome estimate.
    plan.reference.build_bytes = 1_000_000;
    let index = Path::new(&plan.reference.reference.folder);
    assert!(index.starts_with(folder));
    let tools = root.join("tools");
    fs::create_dir(&tools).unwrap();
    for (name, program) in [
        ("simpleaf", simpleaf),
        ("piscem", piscem),
        ("alevin-fry", alevin),
    ] {
        std::os::unix::fs::symlink(program, tools.join(name)).unwrap();
    }
    let _lease = reference::prepare_approved(
        &plan.reference,
        &tools.join("simpleaf"),
        4,
        &|| Ok(()),
        |_| Ok(()),
    )
    .unwrap();
    assert!(index.join("index/piscem_idx.ctab").is_file());
    assert_eq!(
        fs::read_to_string(index.join("index/genes.tsv"))
            .unwrap()
            .lines()
            .count(),
        12
    );
    assert!(fixture.join("genes.gtf").is_file());
}

#[test]
fn counts_synthetic_cells_and_keeps_raw_droplets_for_both_guides() {
    let Some((simpleaf, piscem, alevin)) = tool("simpleaf")
        .zip(tool("piscem"))
        .zip(tool("alevin-fry"))
        .map(|((simpleaf, piscem), alevin)| (simpleaf, piscem, alevin))
    else {
        eprintln!(
            "skipping single-cell FASTQ counting: simpleaf, piscem and alevin-fry are needed"
        );
        return;
    };
    let dir = tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let fixture = Path::new(FIXTURE);
    let mut found = find::find(&fixture.join("fastq"), true).unwrap();
    assert_eq!(found.samples.len(), 10);
    for row in &mut found.samples {
        if matches!(row.name.as_str(), "Lanes" | "Runs") {
            row.sample_name = Some("Shared sample".into());
        }
    }
    let lanes = found
        .samples
        .iter()
        .find(|sample| sample.name == "Lanes")
        .unwrap();
    assert_eq!(lanes.lanes.len(), 2);
    assert_eq!(lanes.lanes[0].run, lanes.lanes[1].run);
    let runs = found
        .samples
        .iter()
        .find(|sample| sample.name == "Runs")
        .unwrap();
    assert_eq!(runs.lanes.len(), 2);
    assert_ne!(runs.lanes[0].run, runs.lanes[1].run);

    let references = root.join("references");
    let mut reference = reference::planned(
        &references,
        ReadsOrganism::Human,
        sandhill_proto::ReadsIndex::SingleCell,
        "fixture",
    );
    let (release, index) = reference::parts(&reference.reference).unwrap();
    fs::create_dir_all(release.join("sources")).unwrap();
    fs::write(release.join(".sandhill-reference"), "GENCODE").unwrap();
    reference.files = [
        ("genome.fa", ReadsReferenceRole::Genome),
        ("genes.gtf", ReadsReferenceRole::Annotation),
    ]
    .into_iter()
    .map(|(name, role)| {
        let source = fixture.join(name);
        fs::copy(&source, release.join("sources").join(name)).unwrap();
        sandhill_proto::ReadsReferenceFile {
            name: name.into(),
            url: String::new(),
            md5: String::new(),
            bytes: fs::metadata(&source).unwrap().len(),
            ready: true,
            sha256: Some(guided::file_sha256(&source).unwrap()),
            role: Some(role),
            input: None,
        }
    })
    .collect();

    let bin = root.join("tools/bin");
    fs::create_dir_all(&bin).unwrap();
    use std::os::unix::fs::symlink;
    for (name, program) in [
        ("simpleaf", simpleaf),
        ("piscem", piscem),
        ("alevin-fry", alevin),
    ] {
        symlink(program, bin.join(name)).unwrap();
    }
    if let Some(program) = tool("Rscript") {
        symlink(program, bin.join("Rscript")).unwrap();
    }
    let simpleaf = bin.join("simpleaf");
    let _lease = reference::prepare(&reference, &simpleaf, 4, &|| Ok(()), |_| Ok(())).unwrap();
    let _other_job = reference::prepare(&reference, &simpleaf, 4, &|| Ok(()), |update| {
        assert!(!matches!(update, reference::Update::Building));
        Ok(())
    })
    .unwrap();
    let genes = fs::read_to_string(index.join("index/genes.tsv")).unwrap();
    assert_eq!(genes.lines().count(), 12);
    assert!(genes.contains("MT-TEST"));
    assert!(!genes.contains("Excluded"));
    let mut filtered = String::new();
    use std::io::Read as _;
    flate2::read::MultiGzDecoder::new(File::open(index.join("filtered.gtf.gz")).unwrap())
        .read_to_string(&mut filtered)
        .unwrap();
    assert!(!filtered.contains("ReadThrough"));

    fs::create_dir_all(references.join("barcodes")).unwrap();
    let barcode_lists: Vec<_> = [
        ("v2", ReadsKit::TenxV2),
        ("v3", ReadsKit::TenxV3),
        ("v4", ReadsKit::TenxV4),
        ("v3-5p", ReadsKit::TenxV35Prime),
    ]
    .into_iter()
    .map(|(label, kit)| {
        let name = format!("barcodes-{label}");
        let list = ReadsBarcodeList {
            name: name.clone(),
            kit,
            url: String::new(),
            sha256: String::new(),
            bytes: 0,
            ready: true,
        };
        fs::copy(
            fixture.join(format!("{name}.txt")),
            barcodes::path(&references, &list),
        )
        .unwrap();
        list
    })
    .collect();
    let lists: Vec<_> = barcode_lists
        .iter()
        .map(|list| {
            kit::List::load(list.kit, barcodes::path(&references, list), &|| Ok(())).unwrap()
        })
        .collect();

    let project = create(
        root.to_str().unwrap(),
        "Synthetic cells",
        ReadsSelection {
            organism: ReadsOrganism::Human,
            samples: found.samples,
            sample_sheet: None,
            reference: None,
        },
        Some(GuidedLanguage::R),
    )
    .unwrap();
    let analysis = guided::read(&project).unwrap();
    assert_eq!(analysis.step_order().len(), 11);
    let all = samples(&project, &analysis).unwrap();
    for folder in [
        ".sandhill/reads",
        ".sandhill/reads/simpleaf",
        "results/reads",
        "results/reads/work",
        "results/reads/logs",
    ] {
        plain_dir(&project.join(folder)).unwrap();
    }
    let home = project.join(".sandhill/reads/simpleaf");
    let tools = ReadsToolsPlan {
        name: "fixture tools".into(),
        folder: bin.parent().unwrap().to_string_lossy().into_owned(),
        tool: "Micromamba".into(),
        state: ReadsToolsState::Ready,
        packages: vec![],
        download_bytes: 0,
        installed_bytes: 0,
        steps: vec![],
    };
    let mut plan = plan::prepare(
        &project,
        &analysis,
        &root.join("installs.tsv"),
        Some(ReadsOptions {
            expected_cells: Some(300),
            ..Default::default()
        }),
        false,
    )
    .unwrap();
    plan.tools = tools;
    plan.reference = reference;
    plan.barcode_lists = barcode_lists;
    plan.script = script(&all, &plan.tools, &plan.reference, 4, &plan.barcode_lists).unwrap();
    plan.cores_to_use = 4;
    super::super::approve(&project, plan).unwrap();
    let mut work = super::super::work(&project).unwrap();
    assert!(
        cells::wait(script_command(&project).arg("setup"), &|| Ok(()))
            .unwrap()
            .success()
    );
    let (_, at) = reference::parts(&work.plan.reference.reference).unwrap();
    let index = at.join("index");
    let probe = kit::Probe {
        project: &project,
        simpleaf: &simpleaf,
        index: &index,
        home: &home,
        lists: &lists,
        threads: 4,
    };
    let sources = super::super::sources(&analysis);
    use ReadsFailureKind::*;
    for (name, expected_kit, expected_failure) in [
        ("OldKit", Some(ReadsKit::TenxV2), None),
        ("NewKit", Some(ReadsKit::TenxV4), None),
        ("FivePrimeShort", Some(ReadsKit::TenxV25Prime), None),
        ("FivePrimeLong", Some(ReadsKit::TenxV35Prime), None),
        ("Swapped", None, Some(SwappedReads)),
        ("Antibody", Some(ReadsKit::TenxV3), Some(GeneExpression)),
    ] {
        let sample = all.iter().find(|sample| sample.name == name).unwrap();
        let scratch = tempfile::tempdir_in(&root).unwrap();
        let (checked, failure) = probe
            .sample(sample, scratch.path(), &sources, &|| Ok(()))
            .unwrap();
        assert_eq!(checked.kit.unwrap().kit, expected_kit, "{name}");
        assert_eq!(failure.map(|issue| issue.kind), expected_failure, "{name}");
    }
    for name in ["OldKit", "NewKit", "Swapped"] {
        work.leave_out.insert(
            name.to_owned(),
            "A separate kit check covered this fixture.".into(),
        );
    }

    // One library is already published when the job is continued.
    let lanes = all.iter().find(|sample| sample.name == "Lanes").unwrap();
    let list = lists
        .iter()
        .find(|list| list.kit == ReadsKit::TenxV3)
        .unwrap();
    count(
        &project,
        &work,
        lanes,
        (list.kit, list),
        &sources,
        &index,
        1_000_000,
    )
    .unwrap();
    let stamp = path(&project, "Lanes").join("complete");
    let modified = fs::metadata(&stamp).unwrap().modified().unwrap();
    event(&project, "begin", "", "").unwrap();
    super::super::save_work(&project, &work).unwrap();
    run_checked(&project, &work, &simpleaf, &index, &home, &lists).unwrap();
    let waiting = super::super::state(&project, None).unwrap();
    assert_eq!(
        waiting.quick_check.stage,
        sandhill_proto::ReadsCheckStage::Paused
    );
    assert!(waiting.assignments_wait_for_counts);
    assert!(waiting.assignment_samples.contains(&"Shared.sample".into()));
    assert!(
        !waiting
            .assignment_samples
            .iter()
            .any(|name| name == "Lanes" || name == "Runs")
    );
    let problems = &waiting.quick_check.problems;
    let find_problem = |library: &str| {
        problems
            .iter()
            .find(|p| p.sample.as_deref() == Some(library))
            .unwrap()
            .clone()
    };
    let wrong = find_problem("OtherOrganism");
    assert_eq!(wrong.kind, LowMapping);
    assert!(wrong.message.contains("human reference. Is this mouse?"));
    assert!(wrong.actions.contains(&ReadsAction::ChangeOrganism));
    let antibody = find_problem("Antibody");
    assert_eq!(antibody.kind, GeneExpression);
    assert_eq!(antibody.actions, [ReadsAction::LeaveOut]);
    use sandhill_proto::ReadsCheckDecision::{GoOn, LeaveOut};
    assert!(super::super::resolve_check(&project, "Antibody", GoOn).is_err());
    for name in ["OtherOrganism", "Antibody"] {
        super::super::resolve_check(&project, name, LeaveOut).unwrap();
    }
    for name in ["Runs", "FivePrimeShort", "FivePrimeLong"] {
        assert_eq!(find_problem(name).kind, LibraryType);
        super::super::resolve_check(&project, name, GoOn).unwrap();
    }
    let work = super::super::work(&project).unwrap();
    event(&project, "begin", "", "").unwrap();
    let partial = run_checked(&project, &work, &simpleaf, &index, &home, &lists).unwrap_err();
    assert!(partial.is::<failure::Partial>(), "{partial:#}");
    assert_eq!(fs::metadata(stamp).unwrap().modified().unwrap(), modified);
    assert!(is_complete(&project, "Runs"));
    assert!(!is_complete(&project, "Truncated"));
    let progress = read_progress(&project).unwrap();
    assert!(progress.failures.iter().any(|issue| {
        issue.sample.as_deref() == Some("Truncated") && issue.kind == DamagedFastq
    }));
    assert!(
        fs::read_to_string(project.join(".sandhill/reads/progress.tsv"))
            .unwrap()
            .contains("finding_cells")
    );
    let analysis = guided::read(&project).unwrap();
    assert_eq!(
        analysis
            .inputs
            .iter()
            .filter(|input| input.role == GuidedInputRole::CellRanger)
            .count(),
        3
    );
    let joined = analysis
        .inputs
        .iter()
        .find(|input| {
            input.sample.as_deref() == Some("Shared.sample")
                && input.role == GuidedInputRole::CellRanger
        })
        .unwrap();
    let joined_relative = &joined.file;
    let merged = project.join(joined_relative);
    let counts = path(&project, "Lanes").join(matrix::FILTERED);
    assert_cells(&counts, fixture);
    let raw = path(&project, "Lanes").join(matrix::RAW);
    assert!(crate::quick::cell_ranger::reject_raw(&raw).is_err());
    assert_eq!(gunzip(&raw.join("barcodes.tsv.gz")).lines().count(), 3300);
    assert!(
        path(&project, "Lanes")
            .join("simpleaf/alevin/quants_mat.mtx")
            .is_file()
    );
    assert_eq!(
        quality(&project, "Runs").unwrap().cells.unwrap().called,
        300
    );
    for (name, kit) in [
        ("FivePrimeShort", ReadsKit::TenxV25Prime),
        ("FivePrimeLong", ReadsKit::TenxV35Prime),
    ] {
        let metrics = quality(&project, name).unwrap().cells.unwrap();
        assert_eq!(metrics.kit, kit);
        assert_eq!(metrics.called, 20);
    }
    let shared = fs::read_to_string(fixture.join("barcodes-v3.txt")).unwrap();
    let shared = shared.lines().next().unwrap();
    for (output, total) in [(matrix::FILTERED, 600), (matrix::RAW, 6600)] {
        let folder = merged.parent().unwrap().join(output);
        let barcodes = gunzip(&folder.join("barcodes.tsv.gz"));
        assert_eq!(barcodes.lines().count(), total);
        for suffix in [1, 2] {
            assert!(
                barcodes
                    .lines()
                    .any(|value| value == format!("{shared}-{suffix}"))
            );
        }
    }
    super::super::finish_failure(&project, &work, &partial).unwrap();
    let leftover = project.join("results/reads/work/Truncated");
    fs::create_dir_all(&leftover).unwrap();
    fs::write(leftover.join("mapping.rad"), "partial").unwrap();
    let cleanup = super::super::plan_cleanup(&project).unwrap();
    assert_eq!(cleanup.items.len(), 1);
    super::super::clean(&project, &cleanup).unwrap();
    assert!(!leftover.exists());
    assert!(is_complete(&project, "Lanes"));
    assert!(merged.is_dir());
    super::super::leave_out_failed(&project, "Truncated").unwrap();
    let done = super::super::state(&project, None).unwrap();
    assert_eq!(done.completed_samples, 4);
    assert_eq!(done.assignment_samples.len(), 3);
    let notice = super::super::notice(&project, "test", "Study", &done).unwrap();
    assert_eq!(notice.title, "Study: cells ready, 3 samples, 640 cells");
    let copied = guided::start_again(&project, GuidedLanguage::Python).unwrap();
    assert_eq!(guided::read(&copied).unwrap().step_order().len(), 12);
    assert_eq!(
        fs::read(copied.join(joined_relative).join("matrix.mtx.gz")).unwrap(),
        fs::read(merged.join("matrix.mtx.gz")).unwrap()
    );
    assert!(is_complete(&copied, "Lanes"));
    assert!(is_complete(&copied, "Runs"));
    assert!(!crate::quick::reads::run::has_work(&copied));
    check_matrix_readers(&project, &copied, joined_relative);
}

fn check_matrix_readers(project: &Path, copied: &Path, joined: &str) {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/quick");
    let counts = project.join(joined);
    if let Some(r) = tool("Rscript").filter(|r| {
        Command::new(r)
            .args([
                "--vanilla",
                "-e",
                "quit(status=if(requireNamespace('Matrix', quietly=TRUE)) 0 else 1)",
            ])
            .status()
            .is_ok_and(|exit| exit.success())
    }) {
        let output = Command::new(r)
            .args([
                "--vanilla",
                "-e",
                r#"
args <- commandArgs(trailingOnly=TRUE)
source(args[1])
reader <- environment(sandhill_quick)
matrix <- reader$sc_mex(args[2])$counts
stopifnot(identical(dim(matrix), c(12L,600L)), all(matrix@x == trunc(matrix@x)))
if (requireNamespace("Seurat", quietly=TRUE) && requireNamespace("SeuratObject", quietly=TRUE)) {
    samples <- list(list(name="Shared sample", path=args[2], condition="Control"))
    found <- sandhill_quick(list(action="sc_read", samples=samples))
    stopifnot(found$facts$samples[[1]]$cells == 600, found$facts$samples[[1]]$raw)
    packages <- c("scop", "thisutils", "ggplot2", "patchwork", "ggsci", "geomtextpath")
    if (all(vapply(packages, requireNamespace, logical(1), quietly=TRUE))) {
        grDevices::pdf(tempfile(fileext=".pdf"))
        sandhill_quick(list(action="sc_quality", samples=samples,
            cutoffs=list(max_mito=100, lower_mads=1000, upper_mads=1000,
                         min_genes=1, min_counts=1, doublets=FALSE),
            output="results/test-filtered.rds"))
        grDevices::dev.off()
        filtered <- readRDS("results/test-filtered.rds")
        stopifnot(ncol(filtered) == 600, all(filtered$condition == "Control"))
    } else {
        message("skipping the R Quality check: scop and its plotting packages are needed")
    }
} else {
    message("skipping the R Guide step: Seurat and SeuratObject are needed")
}
"#,
            ])
            .arg(assets.join("quick.R"))
            .arg(counts)
            .current_dir(project)
            .output()
            .unwrap();
        eprint!("{}", String::from_utf8_lossy(&output.stderr));
        assert!(output.status.success());
    } else {
        eprintln!("skipping the R single-cell reader: Rscript and Matrix are needed");
    }
    let Some(python) = std::env::var_os("SANDHILL_TEST_CELL_PYTHON")
        .map(PathBuf::from)
        .filter(|python| crate::test_runtime::deliberate_python(python))
    else {
        eprintln!(
            "skipping the Python single-cell reader: set SANDHILL_TEST_CELL_PYTHON to a dedicated test interpreter with scanpy"
        );
        return;
    };
    let output = Command::new(python)
        .args([
            "-I",
            "-B",
            "-c",
            r#"
import importlib.util
import sys
import numpy as np
import pandas as pd
import scanpy as sc
spec = importlib.util.spec_from_file_location("guide", sys.argv[1])
guide = importlib.util.module_from_spec(spec)
spec.loader.exec_module(guide)
row, human, mouse = guide.sample_facts({"path": sys.argv[2], "name": "Shared sample"}, sc, pd, np)
assert row["cells"] == 600 and row["genes"] == 12 and row["raw"] and human and not mouse
"#,
        ])
        .arg(assets.join("quick.py"))
        .arg(copied.join(joined))
        .current_dir(copied)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn gunzip(path: &Path) -> String {
    use std::io::Read as _;
    let mut text = String::new();
    flate2::read::MultiGzDecoder::new(File::open(path).unwrap())
        .read_to_string(&mut text)
        .unwrap();
    text
}

fn assert_cells(counts: &Path, fixture: &Path) {
    let barcodes = gunzip(&counts.join("barcodes.tsv.gz"));
    let barcodes: Vec<_> = barcodes.lines().collect();
    assert_eq!(barcodes.len(), 300);
    let features = gunzip(&counts.join("features.tsv.gz"));
    let features: Vec<_> = features
        .lines()
        .map(|row| row.split('\t').next().unwrap())
        .collect();
    let mut values = HashMap::new();
    let file = gunzip(&counts.join("matrix.mtx.gz"));
    let mut lines = file.lines();
    assert_eq!(
        lines.next().unwrap(),
        "%%MatrixMarket matrix coordinate integer general"
    );
    lines.next().unwrap();
    for row in lines {
        let mut fields = row.split_whitespace();
        let gene: usize = fields.next().unwrap().parse().unwrap();
        let cell: usize = fields.next().unwrap().parse().unwrap();
        let molecules: u64 = fields.next().unwrap().parse().unwrap();
        assert!(
            values
                .insert((barcodes[cell - 1], features[gene - 1]), molecules)
                .is_none()
        );
    }
    let mut near = 0;
    let mut tested = 0;
    let expected = fs::read_to_string(fixture.join("expected.tsv")).unwrap();
    for line in expected.lines().filter(|line| line.starts_with("Lanes\t")) {
        let x = line.split('\t').collect::<Vec<_>>();
        let value = values.get(&(x[1], x[2])).copied().unwrap_or(0);
        let expected: u64 = x[3].parse().unwrap();
        near += usize::from(value.abs_diff(expected) <= 1);
        tested += 1;
    }
    assert!(
        near * 100 >= 98 * tested,
        "{near} matches among {tested} planted counts"
    );
}
