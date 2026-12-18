use super::*;
use crate::quick::reads::reference::tests::{FIXTURE, serve_fixture, tool};
use crate::quick::test_common::tempdir;
use sandhill_proto::{
    Call, Known, QuickCard, QuickFactor, ReadsFile, ReadsLane, ReadsOrganism, ReadsReferences,
    ReadsSample, ReadsSelection, client::Client,
};
use std::os::unix::fs::symlink;

const UNMAPPED_SAMPLE: &str = "unmapped_fixture";

fn unmapped_sample(folder: &Path) -> ReadsSample {
    // Synthetic DNA with no 15-base match on either strand of the human fixture.
    let sequence: Vec<_> =
        include_str!("../../../../../../tests/fixtures/reads/unmapped-transcript.fa")
            .lines()
            .skip(1)
            .flat_map(str::bytes)
            .collect();
    let make_mate = |mate: usize| {
        let path = folder.join(format!("{UNMAPPED_SAMPLE}_R{mate}.fastq"));
        let mut file = File::create(&path).unwrap();
        for n in 0..250 {
            let start = (n * 17) % 490;
            let read = if mate == 1 {
                sequence[start..start + 85].to_vec()
            } else {
                sequence[start + 125..start + 210]
                    .iter()
                    .rev()
                    .map(|base| match base {
                        b'A' => b'T',
                        b'T' => b'A',
                        b'G' => b'C',
                        b'C' => b'G',
                        _ => panic!("unexpected base in fixture"),
                    })
                    .collect()
            };
            writeln!(
                file,
                "@{UNMAPPED_SAMPLE}:{n}/{mate}\n{}\n+\n{}",
                String::from_utf8(read).unwrap(),
                "I".repeat(85)
            )
            .unwrap();
        }
        ReadsFile {
            path: path.to_string_lossy().into_owned(),
            bytes: file.metadata().unwrap().len(),
        }
    };
    ReadsSample {
        sample_name: None,
        kit: None,
        expected_cells: None,
        experiment: None,
        name: UNMAPPED_SAMPLE.into(),
        included: true,
        lanes: vec![ReadsLane {
            run: None,
            lane: String::new(),
            read1: make_mate(1),
            read2: Some(make_mate(2)),
        }],
    }
}

pub(super) fn fixture_work(project: &Path, reference: ReadsReferencePlan, bin: &Path) -> Work {
    let analysis = guided::read(project).unwrap();
    let samples = samples(project, &analysis).unwrap();
    let tools = ReadsToolsPlan {
        name: "fixture tools".into(),
        folder: bin.parent().unwrap().to_string_lossy().into_owned(),
        tool: "fixture".into(),
        state: ReadsToolsState::Ready,
        download_bytes: 0,
        installed_bytes: 0,
        steps: vec![],
        packages: [
            ("Salmon", "2.12.0"),
            ("fastp", "1.4.0"),
            ("MultiQC", "1.35"),
            ("tximport", "1.38.2"),
        ]
        .into_iter()
        .map(|(name, version)| sandhill_proto::PlannedPackage {
            name: name.into(),
            version: Some(version.into()),
            source: "fixture".into(),
            spec: name.into(),
        })
        .collect(),
    };
    let script = script(&samples, &analysis, &tools, &reference, 2, true, 0).unwrap();
    approve(
        project,
        ReadsPlan {
            barcode_lists: Vec::new(),
            review: None,
            options: sandhill_proto::ReadsOptions {
                expected_cells: None,
                keep_mapping: false,
                cores: Some(2),
                keep_trimmed: true,
            },
            device_cores: 2,
            memory_bytes: None,
            minimum_cores: 4,
            minimum_memory_bytes: 0,
            full_index_memory_bytes: 0,
            cores_to_use: 2,
            scheduler: None,
            tools,
            reference,
            space: vec![],
            download_bytes: 0,
            estimated_seconds: None,
            problems: vec![],
            script,
        },
    )
    .unwrap();
    work(project).unwrap()
}

#[test]
fn real_quick_check_pauses_on_low_mapping_and_finishes_the_undamaged_samples() {
    let Some((salmon, fastp, multiqc, rscript)) = tool("salmon")
        .zip(tool("fastp"))
        .zip(tool("multiqc").zip(tool("Rscript")))
        .map(|((a, b), (c, d))| (a, b, c, d))
    else {
        eprintln!("skipping Read quality: Salmon, fastp, MultiQC and Rscript are needed");
        return;
    };
    if !Command::new(&rscript)
        .args([
            "--vanilla",
            "-e",
            "quit(status=if(requireNamespace('tximport',quietly=TRUE)) 0 else 1)",
        ])
        .status()
        .is_ok_and(|status| status.success())
    {
        eprintln!("skipping Read quality: R needs tximport");
        return;
    }
    let temporary = tempdir().unwrap();
    let root = temporary.path().canonicalize().unwrap();
    let (reference, web) = serve_fixture(&root.join("references"));
    let reference_lease =
        reference::prepare(&reference, &salmon, 2, &|| Ok(()), |_| Ok(())).unwrap();
    web.join().unwrap();
    let mut found = super::super::find::find(&Path::new(FIXTURE).join("fastq"), false)
        .unwrap()
        .samples;
    let bad = root.join("cut-short_R2.fastq.gz");
    let pair = found.iter_mut().find(|row| row.name == "treated2").unwrap();
    let second = pair.lanes[0].read2.as_mut().unwrap();
    let complete_mate = fs::read(&second.path).unwrap();
    fs::write(&bad, &complete_mate[..500]).unwrap();
    second.path = bad.to_string_lossy().into_owned();
    let unpaired = root.join("interrupted.fastq");
    fs::write(&unpaired, "@single:1\nACGT\n+\n").unwrap();
    found.last_mut().unwrap().lanes[0].read1.path = unpaired.to_string_lossy().into_owned();
    let unmapped = unmapped_sample(&root);
    let mut checksum = File::create(root.join("MD5.txt")).unwrap();
    for file in unmapped.lanes[0].files() {
        use md5::{Digest, Md5};
        let bytes = fs::read(&file.path).unwrap();
        let name = Path::new(&file.path).file_name().unwrap().to_string_lossy();
        writeln!(
            checksum,
            "{}  {name}",
            sandhill_proto::hex(&Md5::digest(bytes))
        )
        .unwrap();
    }
    found.push(unmapped);
    let project = super::super::create(
        root.to_str().unwrap(),
        "Read quality fixture",
        ReadsSelection {
            organism: ReadsOrganism::Human,
            reference: None,
            samples: found,
            sample_sheet: None,
        },
        None,
    )
    .unwrap();
    let bin = root.join("tools/bin");
    fs::create_dir_all(&bin).unwrap();
    for (name, path) in [
        ("salmon", &salmon),
        ("fastp", &fastp),
        ("multiqc", &multiqc),
        ("Rscript", &rscript),
    ] {
        symlink(path, bin.join(name)).unwrap();
    }
    let first_work = fixture_work(&project, reference, &bin);
    event(&project, "begin", "", "").unwrap();
    run_prepared(&project, &first_work, &salmon).unwrap();
    let paused = state(&project, None).unwrap();
    assert_eq!(
        paused.quick_check.stage,
        ReadsCheckStage::Paused,
        "{paused:?}"
    );
    assert_eq!(paused.completed_samples, 0);
    assert!(paused.counts.is_none() && !paused.can_continue);
    assert!(notice(&project, "job-paused", "Read quality fixture", &paused).is_none());
    assert_eq!(paused.quick_check.problems.len(), 1, "{paused:?}");
    let problem = &paused.quick_check.problems[0];
    assert_eq!(problem.kind, ReadsFailureKind::LowMapping, "{problem:?}");
    assert_eq!(problem.sample.as_deref(), Some(UNMAPPED_SAMPLE));
    assert!(problem.message.contains("human reference"));
    assert_eq!(paused.quick_check.checksums[0].matched_files, 2);
    assert!(
        paused
            .failures
            .iter()
            .any(|f| f.kind == ReadsFailureKind::DamagedFastq
                && f.sample.as_deref() == Some("treated2")
                && f.file.as_deref() == bad.to_str())
    );
    assert!(paused.assignments_wait_for_counts);
    assert_eq!(paused.assignment_samples.len(), 7);

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let daemon = crate::Daemon::open(crate::StateDir::new(root.join("daemon-state")))
            .await
            .unwrap();
        let path = project.to_string_lossy().into_owned();
        crate::projects::trust::trust(&daemon.journal, &path).unwrap();
        let socket = root.join("d.sock");
        let listener = tokio::net::UnixListener::bind(&socket).unwrap();
        let serve = tokio::spawn(async move { daemon.serve(listener).await.unwrap() });
        let client = Client::connect_unix(&socket).await.unwrap();
        let references: ReadsReferences = client
            .call(Call::SetReadsReferenceFolder {
                folder: Some(root.join("references").to_string_lossy().into_owned()),
            })
            .await
            .unwrap();
        let entry = references
            .entries
            .iter()
            .find(|entry| entry.reference == first_work.plan.reference.reference)
            .unwrap();
        assert!(entry.in_use && entry.intact && entry.bytes > 0 && entry.source_bytes > 0);
        assert_eq!(entry.analyses[0].name, "Read quality fixture");
        let remove = || Call::RemoveReadsReference {
            reference: entry.reference.clone(),
        };
        assert!(client.call::<ReadsReferences>(remove()).await.is_err());
        let pending: Option<ReadsQuality> = client
            .call(Call::ReadQuality {
                project: path.clone(),
            })
            .await
            .unwrap();
        assert!(pending.is_none());
        assert!(
            client
                .call::<ReadsRunState>(Call::ContinueReads {
                    project: path.clone()
                })
                .await
                .is_err()
        );
        let assignments = QuickFactor::from_pairs(
            "condition".into(),
            [
                ("control1", "control"),
                ("control2", "control"),
                ("control3", "control"),
                ("treated1", "treated"),
            ]
            .into_iter()
            .map(|(a, b)| (a.into(), b.into()))
            .collect(),
        );
        client
            .call::<serde_json::Value>(Call::SaveQuickCard {
                project: path.clone(),
                card: QuickCard {
                    factors: Some(Known::found(vec![assignments])),
                    ..QuickCard::default()
                },
            })
            .await
            .unwrap();

        assert!(resolve_check(&project, UNMAPPED_SAMPLE, ReadsCheckDecision::LeaveOut).unwrap());
        let resumed = work(&project).unwrap();
        event(&project, "begin", "", "").unwrap();
        let failed =
            tokio::task::block_in_place(|| run_prepared(&project, &resumed, &salmon)).unwrap_err();
        finish_failure(&project, &resumed, &failed).unwrap();
        let after: ReadsRunState = client
            .call(Call::ReadsState {
                project: path.clone(),
            })
            .await
            .unwrap();
        assert_eq!(after.quick_check.stage, ReadsCheckStage::Checked);
        assert_eq!(after.left_out[0].sample, UNMAPPED_SAMPLE);
        assert!(after.partial);
        assert_eq!(after.message.as_deref(), Some("4 of 6 samples counted."));
        assert_eq!(after.completed_samples, 4);
        assert_eq!(after.counts.as_deref(), Some(READS_COUNTS));
        assert_eq!(
            after.assignment_samples,
            ["control1", "control2", "control3", "treated1"]
        );
        assert!(!after.assignments_wait_for_counts);
        assert!(
            after
                .samples
                .iter()
                .any(|s| s.name == "treated2" && s.stage == ReadsSampleStage::Failed)
        );
        let partial = notice(&project, "job-partial", "Read quality fixture", &after).unwrap();
        assert_eq!(partial.kind, ReadsNoticeKind::Partial);
        assert_eq!(
            partial.title,
            "Read quality fixture: 4 of 6 samples counted"
        );
        assert!(partial.body.contains("cut-short_R2.fastq.gz"));
        let published: Option<ReadsQuality> = client
            .call(Call::ReadQuality {
                project: path.clone(),
            })
            .await
            .unwrap();
        let quality = published.unwrap();
        assert_eq!(quality.samples.len(), 4);
        let table = fs::read_to_string(project.join(&quality.table)).unwrap();
        assert!(
            table
                .lines()
                .any(|line| line.starts_with("treated1\t") && line.ends_with("\ttreated"))
        );
        for row in &quality.samples {
            assert!(
                row.reads.unwrap() > 1_000 && row.reads.unwrap() < 4_000,
                "{row:?}"
            );
            assert!(row.kept.unwrap() <= row.reads.unwrap());
            assert!(row.counted.unwrap() <= row.kept.unwrap());
            assert!(row.percent_counted.unwrap() > 95., "{row:?}");
            assert!(row.percent_duplicated.is_some(), "{row:?}");
            assert_eq!(row.percent_ribosomal, Some(0.));
            assert_eq!(row.percent_mitochondrial, Some(0.));
            assert!(row.library_type.is_some());
            assert!(
                row.library_type_label
                    .as_ref()
                    .is_some_and(|label| label.starts_with("paired-end"))
            );
        }
        assert_eq!(quality.figures.len(), 2, "{:?}", quality.figure_notes);
        for figure in &quality.figures {
            let png = fs::read(project.join(&figure.file)).unwrap();
            assert!(png.starts_with(b"\x89PNG\r\n\x1a\n") && png.len() > 4_000);
        }
        let html = fs::read_to_string(project.join(quality.multiqc_report.unwrap())).unwrap();
        assert!(html.contains("fastp") && html.contains("Salmon"));
        let analysis = guided::read(&project).unwrap();
        let report = guided::report_text(&analysis, "2026-11-27");
        for word in [
            "Salmon 2.12.0",
            "GENCODE 50 transcripts (GRCh38.p14)",
            "rounded to whole numbers",
            "read-pairs-per-sample.png",
            "ribosomal-rna.png",
            UNMAPPED_SAMPLE,
            "cut-short_R2.fastq.gz",
            "10.1093/bioinformatics/bty560",
            "10.1038/nmeth.4197",
            "10.12688/f1000research.7563.2",
            "10.1093/bioinformatics/btw354",
        ] {
            assert!(report.contains(word), "Report should contain {word}");
        }
        let work_parent = project.join("results/reads/work");
        let leftover = work_parent.join("treated2");
        fs::create_dir(&leftover).unwrap();
        fs::write(leftover.join("trim.fastq.gz"), [0; 100]).unwrap();
        let unrelated = work_parent.join("unrelated");
        fs::write(&unrelated, "keep").unwrap();
        let saved = project.join("results/reads/samples/control1/trimmed-L1_R1.fastq.gz");
        assert!(saved.is_file());
        let clean = |review| Call::CleanReads {
            project: path.clone(),
            review,
        };
        assert!(client.call::<ReadsRunState>(clean(None)).await.is_err());
        let review = || Call::PlanCleanReads {
            project: path.clone(),
        };
        let plan: ReadsCleanupPlan = client.call(review()).await.unwrap();
        assert_eq!(plan.bytes, 100);
        assert_eq!(plan.items[0].path, "results/reads/work/treated2");
        fs::write(leftover.join("another.tmp"), [0; 9]).unwrap();
        assert!(
            client
                .call::<ReadsRunState>(clean(plan.review.clone()))
                .await
                .is_err()
        );
        let plan: ReadsCleanupPlan = client.call(review()).await.unwrap();
        assert_eq!(plan.bytes, 109);
        assert!(
            client
                .call::<ReadsRunState>(clean(Some("different-review".into())))
                .await
                .is_err()
        );
        let cleaned: ReadsRunState = client.call(clean(plan.review)).await.unwrap();
        assert_eq!(cleaned.temporary_bytes, 0);
        assert!(!leftover.exists());
        assert!(unrelated.is_file() && saved.is_file() && bad.is_file());
        assert!(project.join(READS_COUNTS).is_file() && project.join(MULTIQC).is_file());

        let keep: ReadsRunState = client
            .call(Call::LeaveOutFailedRead {
                project: path.clone(),
                sample: "treated3".into(),
            })
            .await
            .unwrap();
        assert!(keep.partial && keep.can_continue);
        assert_eq!(keep.assignment_samples, after.assignment_samples);
        assert!(keep.left_out.iter().any(|row| row.sample == "treated3"));
        let resumed = work(&project).unwrap();
        fs::write(&bad, complete_mate).unwrap();
        let quant = destination(&project, "control1").join("salmon/quant.sf");
        let first_count = fs::metadata(&quant).unwrap().modified().unwrap();
        event(&project, "begin", "", "").unwrap();
        tokio::task::block_in_place(|| run_prepared(&project, &resumed, &salmon)).unwrap();
        let ready: ReadsRunState = client
            .call(Call::ReadsState { project: path })
            .await
            .unwrap();
        assert_eq!(ready.stage, ReadsStage::Done);
        assert_eq!(ready.completed_samples, 5);
        assert_eq!(ready.quick_check.samples.len(), 1);
        assert_eq!(ready.quick_check.samples[0].sample, "treated2");
        assert_eq!(
            fs::metadata(quant).unwrap().modified().unwrap(),
            first_count
        );
        let outcome = notice(&project, "job-ready", "Read quality fixture", &ready).unwrap();
        assert_eq!(outcome.kind, ReadsNoticeKind::Ready);
        assert_eq!(
            outcome.title,
            "Read quality fixture: counts ready, 5 samples"
        );
        drop(reference_lease);
        let references: ReadsReferences = client.call(remove()).await.unwrap();
        assert!(
            references
                .entries
                .iter()
                .all(|row| row.reference != entry.reference)
        );
        assert!(project.join(READS_COUNTS).is_file());
        serve.abort();
        let _ = serve.await;
    });
}
