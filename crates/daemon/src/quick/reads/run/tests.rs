use super::*;
use crate::quick::reads::reference::tests::{FIXTURE, serve_fixture, tool};
use crate::quick::test_common::tempdir;
use sandhill_proto::{
    Call, GuidedStepId, QuickComparison, QuickDeBatch, QuickDeContrast, QuickDeDesign,
    QuickDeMethod, QuickDeOutput, QuickDeSettings, QuickPlot, QuickRequest, QuickResult,
    QuickSettings, QuickTableKind, QuickValues, ReadsOrganism, ReadsSelection, ReadsToolsState,
    SessionInfo, client::Client,
};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::os::unix::process::CommandExt;
use std::process::{Child, Stdio};
use std::time::Instant;

fn wait_until(what: &str, mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(65);
    while !ready() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(25));
    }
}

fn start_script(project: &Path, gate: &Path, log: &str) -> Child {
    let log = File::create(project.join(log)).unwrap();
    Command::new("/bin/bash")
        .arg(READS_SCRIPT)
        .current_dir(project)
        .env("SANDHILL_TEST_GATE", gate)
        .stdout(log.try_clone().unwrap())
        .stderr(log)
        .process_group(0)
        .spawn()
        .unwrap()
}

#[test]
fn counts_real_reads_stops_continues_and_hands_counts_to_the_r_steps() {
    let Some((salmon, fastp, multiqc, rscript)) = tool("salmon")
        .zip(tool("fastp"))
        .zip(tool("multiqc").zip(tool("Rscript")))
        .map(|((a, b), (c, d))| (a, b, c, d))
    else {
        eprintln!("skipping the FASTQ run: Salmon, fastp, MultiQC and Rscript are needed");
        return;
    };
    if !Command::new(&rscript)
        .args([
            "--vanilla",
            "-e",
            "quit(status=if(requireNamespace('tximport',quietly=TRUE)) 0 else 1)",
        ])
        .status()
        .is_ok_and(|exit| exit.success())
    {
        eprintln!("skipping the FASTQ run: R needs tximport");
        return;
    }
    let dir = tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let (reference, web) = serve_fixture(&root.join("references"));
    let _reference = reference::prepare(&reference, &salmon, 2, &|| Ok(()), |_| Ok(())).unwrap();
    web.join().unwrap();

    let found = crate::quick::reads::find::find(&Path::new(FIXTURE).join("fastq"), false).unwrap();
    assert_eq!(found.samples.len(), 6);
    assert_eq!(found.samples[0].lanes.len(), 2);
    assert_eq!(found.samples.last().unwrap().lanes[0].read2, None);
    let project = crate::quick::reads::create(
        root.to_str().unwrap(),
        "study with spaces",
        ReadsSelection {
            organism: ReadsOrganism::Human,
            reference: None,
            samples: found.samples,
            sample_sheet: None,
        },
        None,
    )
    .unwrap();
    let bin = root.join("tools/bin");
    fs::create_dir_all(&bin).unwrap();
    for (name, program) in [
        ("salmon", salmon),
        ("multiqc", multiqc),
        ("Rscript", rscript),
    ] {
        symlink(program, bin.join(name)).unwrap();
    }
    // Pause the second sample on the first pass, so Stop doesn't depend on
    // how much faster the next test machine runs the real tools.
    let script_path = bin.join("fastp");
    fs::write(&script_path, format!(
        "#!/bin/bash\nif [[ \"$*\" == *control2* ]]; then\n  for i in $(seq 1 300); do\n    [[ -e \"$SANDHILL_TEST_GATE\" ]] && break\n    sleep .1\n  done\nfi\nexec {} \"$@\"\n",
        shell_quote(&fastp.to_string_lossy()),
    )).unwrap();
    fs::set_permissions(&script_path, fs::Permissions::from_mode(0o700)).unwrap();
    let tools = ReadsToolsPlan {
        name: "fixture tools".into(),
        folder: bin.parent().unwrap().to_string_lossy().into_owned(),
        tool: "fixture".into(),
        state: ReadsToolsState::Ready,
        packages: vec![],
        download_bytes: 0,
        installed_bytes: 0,
        steps: vec![],
    };
    let analysis = guided::read(&project).unwrap();
    let samples = samples(&project, &analysis).unwrap();
    plain_dir(&project.join(CONTROL)).unwrap();
    quick_run::write_templates(&project).unwrap();
    fs::write(
        project.join(READS_SCRIPT),
        script(&samples, &analysis, &tools, &reference, 2, false, 0).unwrap(),
    )
    .unwrap();

    // The broken compressed FASTQ is in the test home. The repo fixture
    // and everything else linked by the count are read-only.
    let damaged = analysis
        .inputs
        .iter()
        .find(|input| input.sample.as_deref() == Some("treated2"))
        .unwrap();
    let link = project.join(&damaged.file);
    let good = fs::read_link(&link).unwrap();
    let broken = root.join("truncated.fastq.gz");
    fs::write(&broken, &fs::read(&good).unwrap()[..500]).unwrap();
    fs::remove_file(&link).unwrap();
    symlink(&broken, &link).unwrap();

    event(&project, "begin", "", "").unwrap();
    let gate = root.join("continue");
    let mut job = start_script(&project, &gate, "first.log");
    wait_until("control2 trimming", || {
        let progress = read_progress(&project).unwrap();
        progress
            .samples
            .get("control2")
            .is_some_and(|state| state.0 == ReadsSampleStage::Trimming)
            || job.try_wait().unwrap().is_some()
    });
    assert!(
        job.try_wait().unwrap().is_none(),
        "{}",
        fs::read_to_string(project.join("first.log")).unwrap()
    );
    assert!(complete(&project, "control1"));
    let first = destination(&project, "control1").join("salmon/quant.sf");
    let modified = fs::metadata(&first).unwrap().modified().unwrap();
    assert!(!complete(&project, "control2"));
    // SAFETY: this child is unreaped, and created its own process group.
    unsafe { libc::kill(-(job.id() as i32), libc::SIGTERM) };
    assert!(!job.wait().unwrap().success());
    let stopped = state(&project, None).unwrap();
    assert_eq!(stopped.stage, ReadsStage::Stopped);
    assert_eq!(stopped.completed_samples, 1);
    assert_eq!(stopped.samples[1].stage, ReadsSampleStage::Waiting);
    fs::write(&gate, "").unwrap();

    event(&project, "begin", "", "").unwrap();
    let mut job = start_script(&project, &gate, "second.log");
    wait_until("the continued count", || job.try_wait().unwrap().is_some());
    assert!(
        job.wait().unwrap().success(),
        "{}",
        fs::read_to_string(project.join("second.log")).unwrap()
    );
    let progress = read_progress(&project).unwrap();
    assert_eq!(progress.samples["treated2"].0, ReadsSampleStage::Failed);
    assert!(
        progress.samples["treated2"]
            .1
            .as_deref()
            .unwrap()
            .contains("damaged")
    );
    assert!(complete(&project, "treated3"));
    assert_eq!(fs::metadata(&first).unwrap().modified().unwrap(), modified);
    assert!(
        fs::read_to_string(project.join("second.log"))
            .unwrap()
            .contains("Keeping the finished counts for control1")
    );
    let path = project.join(READS_COUNTS);
    assert!(
        !fs::read_to_string(&path)
            .unwrap()
            .lines()
            .next()
            .unwrap()
            .contains("treated2")
    );
    fs::remove_file(&link).unwrap();
    symlink(good, &link).unwrap();

    event(&project, "begin", "", "").unwrap();
    let mut job = start_script(&project, &gate, "third.log");
    wait_until("the fixed count", || job.try_wait().unwrap().is_some());
    assert!(
        job.wait().unwrap().success(),
        "{}",
        fs::read_to_string(project.join("third.log")).unwrap()
    );
    let progress = read_progress(&project).unwrap();
    assert!(progress.summed);
    assert!(progress.report_ready);
    assert!(progress.samples["treated2"].0 == ReadsSampleStage::Done);
    let raw_progress = fs::read_to_string(project.join(PROGRESS)).unwrap();
    assert!(raw_progress.contains("\tcontrol1\tcounting\n"));
    assert!(raw_progress.contains("\t\tadding_up_counts\n"));
    assert!(raw_progress.contains("\t\tmaking_report\n"));
    assert!(raw_progress.contains("\tcontrol1\tdone\n"));
    assert_eq!(raw_progress.matches("\tcontrol1\ttrimming\n").count(), 1);
    assert_eq!(fs::metadata(&first).unwrap().modified().unwrap(), modified);
    let mut digests = HashMap::new();
    sync_completed(&project, &samples, &mut digests, true).unwrap();
    hand_over(&project).unwrap();
    stage(&project, "done", "").unwrap();
    let ended = state(&project, None).unwrap();
    assert_eq!(ended.stage, ReadsStage::Done);
    assert_eq!(ended.completed_samples, 6);
    assert_eq!(ended.counts.as_deref(), Some(READS_COUNTS));
    assert_eq!(ended.multiqc_report.as_deref(), Some(MULTIQC));
    assert!(
        ended
            .samples
            .iter()
            .all(|row| row.percent_counted.is_some_and(|mapped| mapped > 95.))
    );
    let html = fs::read_to_string(project.join(MULTIQC)).unwrap();
    assert!(html.contains("fastp") && html.contains("Salmon"));
    for sample in &samples {
        assert!(
            !fs::read_dir(destination(&project, &sample.name))
                .unwrap()
                .flatten()
                .any(|file| file.file_name().to_string_lossy().starts_with("trimmed-"))
        );
    }
    let updated = guided::read(&project).unwrap();
    assert!(updated.inputs.iter().all(|file| file.sha256.len() == 64));
    assert!(
        updated
            .inputs
            .iter()
            .any(|file| file.file == READS_COUNTS && file.role.is_counts())
    );

    let expected = fs::read_to_string(Path::new(FIXTURE).join("expected.tsv")).unwrap();
    check_counts(&project, &fs::read_to_string(path).unwrap(), &expected);
    check_guide(&project);
}

pub(super) fn check_counts(project: &Path, counts: &str, expected: &str) {
    let mut actual = counts.lines();
    let header = actual.next().unwrap().split('\t').collect::<Vec<_>>();
    assert_eq!(&header[..2], &["gene_id", "gene_name"]);
    let mut known = expected.lines();
    let names = known
        .next()
        .unwrap()
        .split('\t')
        .skip(1)
        .collect::<Vec<_>>();
    assert_eq!(header[2..], names);
    let actual: HashMap<_, _> = actual
        .map(|line| {
            let cells = line.split('\t').collect::<Vec<_>>();
            assert!(!cells[1].is_empty());
            (
                cells[0],
                cells[2..]
                    .iter()
                    .map(|s| s.parse::<i64>().unwrap())
                    .collect::<Vec<_>>(),
            )
        })
        .collect();
    assert_eq!(actual.len(), 36);
    let truth = known
        .map(|line| {
            let (gene, counts) = line.split_once('\t').unwrap();
            (
                gene,
                counts
                    .split('\t')
                    .map(|n| n.parse::<i64>().unwrap())
                    .collect::<Vec<_>>(),
            )
        })
        .collect::<HashMap<_, _>>();
    let annotation = fs::read_to_string(Path::new(FIXTURE).join("transcripts.fa")).unwrap();
    let genes: HashMap<_, _> = annotation
        .lines()
        .filter_map(|line| line.strip_prefix('>')?.split_once('|'))
        .collect();
    for (i, sample) in names.iter().enumerate() {
        let mut errors = 0;
        let quant =
            fs::read_to_string(destination(project, sample).join("salmon/quant.sf")).unwrap();
        for row in quant.lines().skip(1) {
            let (tx, n) = row.split_once('\t').unwrap();
            let gene = genes[tx];
            let raw = n.rsplit_once('\t').unwrap().1.parse::<f64>().unwrap();
            let expected = truth[gene][i];
            assert!(
                (raw - expected as f64).abs() <= (3 + expected / 15) as f64,
                "{sample} {gene}: Salmon assigned {raw}, expected {expected}"
            );
            let scaled = actual[gene][i];
            errors += (scaled - expected).abs();
            if *sample != "treated3" {
                assert!(
                    (scaled - expected).abs() <= 6 + expected / 3,
                    "{sample} {gene}: tximport scaled to {scaled}, expected {expected}"
                );
            }
        }
        let raw_total: i64 = truth.values().map(|row| row[i]).sum();
        let total: i64 = actual.values().map(|row| row[i]).sum();
        // Bias corrections may redistribute reads within a library,
        // especially for the single-end sample. Check the full profile too.
        assert!(
            errors * 3 < raw_total,
            "{sample}: sum of gene count errors {errors}, total {raw_total}"
        );
        assert!(
            (total - raw_total).abs() < 30,
            "{sample}: counts total {total}, expected {raw_total}"
        );
    }
}

pub(super) fn check_guide(project: &Path) {
    let Some(rscript) = crate::agents::find("Rscript") else {
        eprintln!("skipping the R Guide: Rscript is missing");
        return;
    };
    if !Command::new(rscript)
        .args(["--vanilla", "-e", "quit(status=if(all(vapply(c('DESeq2','jsonlite'),requireNamespace,TRUE,quietly=TRUE))) 0 else 1)"])
        .stdin(Stdio::null())
        .status().is_ok_and(|exit| exit.success())
    {
        eprintln!("skipping the R Guide: DESeq2 and jsonlite are needed");
        return;
    }
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        if crate::kernel::find_kernelspec("ir", None).await.is_err() {
            eprintln!("skipping the R Guide: the IRkernel kernel is missing");
            return;
        }
        let state = crate::StateDir::new(project.parent().unwrap().join("r-state"));
        let daemon = crate::Daemon::open(state).await.unwrap();
        let project_name = project.to_str().unwrap().to_owned();
        crate::projects::trust::trust(&daemon.journal, &project_name).unwrap();
        let socket = project.parent().unwrap().join("r.sock");
        let listener = tokio::net::UnixListener::bind(&socket).unwrap();
        let serving = tokio::spawn(async move { daemon.serve(listener).await.unwrap() });
        let client = Client::connect_unix(&socket).await.unwrap();
        let session: SessionInfo = client
            .call(Call::StartSession {
                kernel: "ir".into(),
                cwd: Some(project_name.clone()),
                project: Some(project_name.clone()),
            })
            .await
            .unwrap();
        let quick = |step, request| {
            client.call::<QuickResult>(Call::QuickRun {
                session: session.id.clone(),
                project: project_name.clone(),
                request,
                guided_step: Some(step),
            })
        };
        let load = |file: &str, name: &str| QuickRequest::Load {
            file: file.into(),
            sheet: None,
            name: name.into(),
        };
        let loaded = quick(GuidedStepId::Samples, load(READS_COUNTS, "counts"))
            .await
            .unwrap();
        assert!(loaded.problem.is_none(), "{:?}", loaded.problem);
        let table = loaded.table.unwrap();
        let fixture_rows = usize::try_from(table.rows).unwrap();
        assert_eq!(fixture_rows, 36);
        assert_eq!(table.recognition.kind, QuickTableKind::Counts);
        assert_eq!(table.recognition.gene.as_deref(), Some("gene_id"));
        assert!(
            table
                .columns
                .iter()
                .any(|column| column.name == "gene_name")
        );
        let samples = table.recognition.samples;
        assert_eq!(samples.len(), 6);

        // Pad the measured counts to 82,323 genes with all-zero rows.
        let sparse = "data/fixture-sparse-counts.tsv";
        fs::copy(project.join(READS_COUNTS), project.join(sparse)).unwrap();
        let mut counts = std::io::BufWriter::new(
            fs::OpenOptions::new()
                .append(true)
                .open(project.join(sparse))
                .unwrap(),
        );
        for i in fixture_rows..82_323 {
            writeln!(counts, "ENSG9{i:010}\tUnexpressed{i}\t0\t0\t0\t0\t0\t0").unwrap();
        }
        counts.flush().unwrap();
        drop(counts);
        let loaded = quick(GuidedStepId::Samples, load(sparse, "counts"))
            .await
            .unwrap();
        assert_eq!(loaded.table.unwrap().rows, 82_323);

        let mut sheet = String::from("sample\tcondition\n");
        for sample in &samples {
            let group = sample.trim_end_matches(|c: char| c.is_ascii_digit());
            writeln!(sheet, "{sample}\t{group}").unwrap();
        }
        fs::write(project.join("data/fixture-conditions.tsv"), sheet).unwrap();
        let sheet = quick(
            GuidedStepId::Samples,
            load("data/fixture-conditions.tsv", "conditions"),
        )
        .await
        .unwrap();
        assert!(sheet.table.is_some(), "{:?}", sheet.problem);
        let factors = quick(
            GuidedStepId::Samples,
            QuickRequest::Factors {
                table: "conditions".into(),
                key: "sample".into(),
            },
        )
        .await
        .unwrap()
        .factors;
        assert_eq!(factors[0].levels, ["control", "treated"]);

        let result = quick(
            GuidedStepId::Quality,
            QuickRequest::Quality {
                table: "counts".into(),
                settings: Box::new(QuickSettings {
                    samples: samples.clone(),
                    groups: factors[0].assignments.clone(),
                    ..Default::default()
                }),
            },
        )
        .await
        .unwrap();
        assert!(result.problem.is_none(), "{:?}", result.problem);
        assert_eq!(
            result.facts["libraries"].as_array().unwrap().len(),
            samples.len()
        );
        assert!(!result.facts["checks"].as_array().unwrap().is_empty());

        let comparison = QuickComparison {
            higher: "treated".into(),
            lower: "control".into(),
        };
        let plot_settings = QuickSettings {
            gene: Some("gene_id".into()),
            label: Some("gene_name".into()),
            fc: Some("log2FoldChange".into()),
            padj: Some("padj".into()),
            expression_table: Some("normalized".into()),
            samples: samples.clone(),
            values: Some(QuickValues::Logged),
            groups: factors[0].assignments.clone(),
            group_levels: factors[0].levels.clone(),
            comparison: Some(comparison.clone()),
            ..Default::default()
        };
        let result = quick(
            GuidedStepId::Changed,
            QuickRequest::Differential {
                table: "counts".into(),
                settings: Box::new(QuickDeSettings {
                    method: QuickDeMethod::Deseq2,
                    design: QuickDeDesign {
                        formula: "~ condition".into(),
                        factors,
                        numeric: None,
                        combined: None,
                    },
                    reduced: None,
                    batch: QuickDeBatch::None,
                    shrink: false,
                    quality_weights: false,
                    gene: "gene_id".into(),
                    label: Some("gene_name".into()),
                    samples,
                    cutoffs: Default::default(),
                    outputs: vec![QuickDeOutput {
                        name: "changed".into(),
                        comparison,
                        contrast: QuickDeContrast::Levels {
                            factor: "condition".into(),
                            higher: "treated".into(),
                            lower: "control".into(),
                            at: Vec::new(),
                        },
                    }],
                    normalized: "normalized".into(),
                    directory: "results".into(),
                }),
            },
        )
        .await
        .unwrap();
        assert!(result.problem.is_none(), "{:?}", result.problem);
        let changed = project.join("results/changed.csv");
        let saved = fs::read_to_string(&changed).unwrap();
        // The count table and the results keep their row order.
        let fixture_results = saved
            .lines()
            .take(fixture_rows + 1)
            .collect::<Vec<_>>()
            .join("\n");
        let rows =
            crate::quick::geo::counts::sample_sheet("changed.csv", fixture_results.as_bytes())
                .unwrap();
        let mut rows = rows.iter();
        let header = rows.next().unwrap();
        let at = |field| header.iter().position(|h| h == field).unwrap();
        let (gene, fold, padj) = (at("gene_id"), at("log2FoldChange"), at("padj"));
        let mut raised: Vec<_> = rows
            .filter(|row| {
                row[fold].parse::<f64>().is_ok_and(|fold| fold > 1.)
                    && row[padj].parse::<f64>().is_ok_and(|adj| adj < 0.05)
            })
            .map(|row| row[gene].as_str())
            .collect();
        let truth = fs::read_to_string(Path::new(FIXTURE).join("expected.tsv")).unwrap();
        let mut expected: Vec<_> = truth
            .lines()
            .skip(1)
            .take(2)
            .map(|row| row.split_once('\t').unwrap().0)
            .collect();
        expected.sort_unstable();
        raised.sort_unstable();
        assert_eq!(raised, expected);

        let plot = quick(
            GuidedStepId::Changed,
            QuickRequest::Plot {
                plot: QuickPlot::ResultsHeatmap,
                table: "changed".into(),
                settings: Box::new(plot_settings),
                output: None,
            },
        )
        .await
        .unwrap();
        assert!(plot.problem.is_none(), "{:?}", plot.problem);
        assert!(plot.figures.is_empty(), "{:?}", plot.figures);
        assert_eq!(
            plot.sentence.as_deref(),
            Some("Heatmap skipped because normalized expression values are missing for the changed genes.")
        );
        let history = client.history(&session.id, 0, None).await.unwrap();
        assert_eq!(
            history
                .events
                .iter()
                .filter(|event| event.msg_type == "stream" && event.content["name"] == "stdout")
                .filter_map(|event| event.content["text"].as_str())
                .flat_map(str::lines)
                .filter(|line| Some(*line) == plot.sentence.as_deref())
                .count(),
            1
        );
        assert!(
            !project
                .join("results/figures/find-changed-genes-heatmap-treated-vs-control.png")
                .exists()
        );
        assert_eq!(fs::read_to_string(changed).unwrap(), saved);
        serving.abort();
        let _ = serving.await;
    });
}
