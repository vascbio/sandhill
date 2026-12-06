use super::*;
use crate::quick::reads::reference::tests::{FIXTURE, tool};
use crate::quick::test_common::tempdir;
use sandhill_proto::{
    Call, GuidedLanguage, QuickInstalling, ReadsIndex, ReadsOrganism, ReadsReferenceCheck,
    ReadsReferenceChunk, ReadsReferenceFetchPlan, ReadsReferenceInput, ReadsReferenceOrigin,
    ReadsReferenceSend, ReadsReferenceSendFile, ReadsReferenceSpecies, ReadsReferences,
    ReadsSelection, client::Client,
};
use std::os::unix::fs::symlink;

#[test]
fn a_custom_transcript_reference_counts_reads_with_its_own_gene_symbols() {
    let Some((salmon, fastp, multiqc, rscript)) = tool("salmon")
        .zip(tool("fastp"))
        .zip(tool("multiqc").zip(tool("Rscript")))
        .map(|((a, b), (c, d))| (a, b, c, d))
    else {
        eprintln!("skipping the custom reference: Salmon, fastp, MultiQC and Rscript are needed");
        return;
    };
    if !Command::new(&rscript)
        .args([
            "--vanilla",
            "-e",
            "quit(status=if(requireNamespace('tximport', quietly=TRUE)) 0 else 1)",
        ])
        .status()
        .is_ok_and(|exit| exit.success())
    {
        eprintln!("skipping the custom reference: R needs tximport");
        return;
    }

    let dir = tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let input = Path::new(FIXTURE);
    let chosen = root.join("Chosen annotations.gtf");
    let annotation = fs::read_to_string(input.join("annotation.gtf")).unwrap();
    fs::write(&chosen, annotation.replace("MKNK2", "Fixture_MKNK2")).unwrap();
    let choice = ReadsReferenceInput::Files {
        name: "Tiny reference".into(),
        genome: None,
        annotation: chosen.to_string_lossy().into_owned(),
        transcripts: Some(input.join("transcripts.fa").to_string_lossy().into_owned()),
    };
    let selection = ReadsSelection {
        organism: ReadsOrganism::Other,
        reference: Some(choice),
        samples: super::super::find::find(&input.join("fastq"), false)
            .unwrap()
            .samples,
        sample_sheet: None,
    };
    let project = super::super::create(
        root.to_str().unwrap(),
        "Custom reference fixture",
        selection.clone(),
        None,
    )
    .unwrap();
    let plan = reference::plan_selection(
        &root.join("another volume"),
        &selection,
        ReadsIndex::Full,
        &tools::salmon_version(),
    )
    .unwrap();
    assert_eq!(plan.reference.index, ReadsIndex::Small);
    assert!(plan.copy_bytes > 0 && plan.download_bytes == 0);
    let _lease = reference::prepare_approved(&plan, &salmon, 2, &|| Ok(()), |_| Ok(())).unwrap();
    let bin = root.join("tools/bin");
    fs::create_dir_all(&bin).unwrap();
    for (name, tool) in [
        ("salmon", &salmon),
        ("fastp", &fastp),
        ("multiqc", &multiqc),
        ("Rscript", &rscript),
    ] {
        symlink(tool, bin.join(name)).unwrap();
    }
    let work = super::phase2_tests::fixture_work(&project, plan.clone(), &bin);
    event(&project, "begin", "", "").unwrap();
    run_prepared(&project, &work, &salmon).unwrap();
    let paused = state(&project, None).unwrap();
    assert_eq!(paused.quick_check.stage, ReadsCheckStage::Paused);
    let warning = &paused.quick_check.problems[0];
    assert_eq!(warning.kind, ReadsFailureKind::LibraryType);
    assert_eq!(warning.sample.as_deref(), Some("treated3"));
    assert!(resolve_check(&project, "treated3", ReadsCheckDecision::GoOn).unwrap());
    event(&project, "begin", "", "").unwrap();
    run_prepared(&project, &super::work(&project).unwrap(), &salmon).unwrap();
    let ended = state(&project, None).unwrap();
    assert_eq!(
        (ended.stage, ended.completed_samples),
        (ReadsStage::Done, 6)
    );
    let counts = fs::read_to_string(project.join(READS_COUNTS)).unwrap();
    assert!(counts.contains("\tFixture_MKNK2\t"));
    let expected = fs::read_to_string(input.join("expected.tsv")).unwrap();
    super::tests::check_counts(&project, &counts, &expected);
    let recorded = guided::read(&project).unwrap();
    assert_eq!(
        recorded.reads.as_ref().unwrap().reference.as_ref(),
        Some(&plan.reference)
    );
    assert!(
        summary::methods(&recorded, &[])
            .unwrap()
            .contains("user-supplied Tiny reference")
    );
    super::tests::check_guide(&project);
}

#[tokio::test]
async fn the_wire_lists_pinned_species_checks_files_and_reviews_transfer_on_each_device() {
    let dir = tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let daemon = crate::Daemon::open(crate::StateDir::new(root.join("daemon-state")))
        .await
        .unwrap();
    let socket = root.join("d.sock");
    let listener = tokio::net::UnixListener::bind(&socket).unwrap();
    let serving = tokio::spawn(async move { daemon.serve(listener).await.unwrap() });
    let client = Client::connect_unix(&socket).await.unwrap();
    let catalog: Vec<ReadsReferenceSpecies> = client.call(Call::ListReadsOrganisms).await.unwrap();
    let zebrafish = catalog
        .iter()
        .find(|item| item.species == "danio_rerio")
        .unwrap();
    assert_eq!((&*zebrafish.release, &*zebrafish.genome), ("116", "GRCz11"));
    assert!(
        catalog
            .iter()
            .any(|item| item.species == "rattus_norvegicus" && item.genome == "GRCr8")
    );
    let own = ReadsReferenceInput::Files {
        name: "Tiny reference".into(),
        genome: None,
        annotation: Path::new(FIXTURE)
            .join("annotation.gtf")
            .to_string_lossy()
            .into_owned(),
        transcripts: Some(
            Path::new(FIXTURE)
                .join("transcripts.fa")
                .to_string_lossy()
                .into_owned(),
        ),
    };
    let checked: ReadsReferenceCheck = client
        .call(Call::CheckReadsReference {
            reference: own,
            single_cell: false,
        })
        .await
        .unwrap();
    assert!(checked.problems.is_empty());
    assert_eq!(checked.genes, Some(36));
    let mut samples = super::super::find::find(&Path::new(FIXTURE).join("fastq"), false)
        .unwrap()
        .samples;
    samples.truncate(2);
    let selection = ReadsSelection {
        organism: ReadsOrganism::Other,
        samples,
        sample_sheet: None,
        reference: Some(ReadsReferenceInput::Ensembl {
            species: zebrafish.species.clone(),
        }),
    };
    let name: String = client
        .call(Call::CreateReads {
            language: None,
            parent: root.to_string_lossy().into_owned(),
            name: "Study".into(),
            selection,
        })
        .await
        .unwrap();
    let folder = root.join("server reference");
    let _: ReadsReferences = client
        .call(Call::SetReadsReferenceFolder {
            folder: Some(folder.to_string_lossy().into_owned()),
        })
        .await
        .unwrap();
    let reviewed: ReadsPlan = client
        .call(Call::PlanReadsSmallerIndex {
            project: name.clone(),
            options: None,
        })
        .await
        .unwrap();
    assert_eq!(
        reviewed.reference.reference.origin,
        ReadsReferenceOrigin::Ensembl {
            species: "danio_rerio".into(),
            name: "Zebrafish".into()
        }
    );
    assert_eq!(reviewed.reference.files.len(), 3);
    assert!(
        reviewed
            .reference
            .files
            .iter()
            .all(|pin| pin.sha256.as_ref().is_some_and(|digest| digest.len() == 64))
    );
    assert!(
        reviewed
            .reference
            .files
            .iter()
            .any(|pin| pin.name.ends_with(".chr_patch_hapl_scaff.gtf.gz"))
    );
    assert!(
        client
            .call::<ReadsReferenceSend>(Call::ReadsReferenceSend {
                project: name.clone(),
                pipeline: false,
            })
            .await
            .is_err()
    );
    approve(Path::new(&name), reviewed.clone()).unwrap();
    let receiver: ReadsReferenceSend = client
        .call(Call::ReadsReferenceSend {
            project: name.clone(),
            pipeline: false,
        })
        .await
        .unwrap();
    assert!(
        receiver
            .files
            .iter()
            .all(|file| file.received == 0 && !file.ready)
    );
    assert_eq!(
        receiver.space.needed_bytes,
        reviewed.reference.download_bytes
    );
    assert!(Path::new(&receiver.reference.folder).starts_with(&folder));

    // A new location does not change the approved destination. The source
    // uses its own setting even if the supplied reference came from a server.
    let mac_folder = root.join("mac reference");
    let _: ReadsReferences = client
        .call(Call::SetReadsReferenceFolder {
            folder: Some(mac_folder.to_string_lossy().into_owned()),
        })
        .await
        .unwrap();
    let source: ReadsReferenceFetchPlan = client
        .call(Call::PlanReadsReferenceFetch {
            reference: receiver.reference.clone(),
            barcode_kits: Vec::new(),
            source_files: None,
        })
        .await
        .unwrap();
    assert!(Path::new(&source.reference.folder).starts_with(&mac_folder));
    assert_eq!(source.download_bytes, receiver.space.needed_bytes);
    let still_saved: ReadsReferenceSend = client
        .call(Call::ReadsReferenceSend {
            project: name.clone(),
            pipeline: false,
        })
        .await
        .unwrap();
    assert_eq!(still_saved.reference, receiver.reference);
    assert!(!folder.exists() && !mac_folder.exists());
    let error = client
        .call::<QuickInstalling>(Call::FetchReadsReference {
            reference: receiver.reference.clone(),
            barcode_kits: Vec::new(),
            source_files: None,
        })
        .await
        .unwrap_err();
    assert!(error.to_string().contains("Review the Mac download again"));
    let first = &receiver.files[0].name;
    let error = client
        .call::<ReadsReferenceSendFile>(Call::ReceiveReadsReferenceChunk {
            project: name.clone(),
            reference: receiver.reference.clone(),
            file: first.clone(),
            chunk: ReadsReferenceChunk {
                offset: 1,
                data: "dGlueQ==".into(),
            },
            pipeline: false,
        })
        .await
        .unwrap_err();
    assert!(error.to_string().contains("received 0 bytes"));

    // A partially saved file remains visible and removable at the older location.
    // No published data is fetched or used in this test.
    let path = Path::new(&receiver.reference.folder)
        .parent()
        .unwrap()
        .join("sources");
    let partial = path.join(format!(".{first}.send-part"));
    fs::write(&partial, b"tiny").unwrap();
    let resumed: ReadsReferenceSend = client
        .call(Call::ReadsReferenceSend {
            project: name,
            pipeline: false,
        })
        .await
        .unwrap();
    assert_eq!(resumed.files[0].received, 4);
    assert!(!resumed.files[0].ready);
    let storage: ReadsReferences = client.call(Call::ListReadsReferences).await.unwrap();
    let saved = storage
        .entries
        .iter()
        .find(|entry| entry.reference == receiver.reference)
        .unwrap();
    assert!(saved.sources_only && !saved.intact && !saved.in_use && saved.removable_bytes == 4);
    let removed: ReadsReferences = client
        .call(Call::RemoveReadsReference {
            reference: saved.reference.clone(),
        })
        .await
        .unwrap();
    assert!(
        removed
            .entries
            .iter()
            .all(|entry| entry.reference != receiver.reference)
    );
    assert!(!partial.exists());

    let fixture = Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/cells"
    ));
    let mut samples = super::super::find::find(&fixture.join("fastq"), true)
        .unwrap()
        .samples;
    samples.truncate(1);
    samples[0].kit = Some(sandhill_proto::ReadsKit::TenxV25Prime);
    let cell_study: String = client
        .call(Call::CreateReads {
            parent: root.to_string_lossy().into_owned(),
            name: "Single-cell study".into(),
            language: Some(GuidedLanguage::Python),
            selection: ReadsSelection {
                organism: ReadsOrganism::Other,
                samples,
                sample_sheet: None,
                reference: Some(ReadsReferenceInput::Ensembl {
                    species: zebrafish.species.clone(),
                }),
            },
        })
        .await
        .unwrap();
    let cell_plan: ReadsPlan = client
        .call(Call::PlanReads {
            project: cell_study.clone(),
            options: Default::default(),
        })
        .await
        .unwrap();
    assert_eq!(cell_plan.reference.reference.index, ReadsIndex::SingleCell);
    assert_eq!(
        cell_plan
            .reference
            .files
            .iter()
            .map(|pin| pin.role.unwrap())
            .collect::<Vec<_>>(),
        [
            sandhill_proto::ReadsReferenceRole::Annotation,
            sandhill_proto::ReadsReferenceRole::Genome
        ]
    );
    let list = &cell_plan.barcode_lists[0];
    assert_eq!(cell_plan.barcode_lists.len(), 1);
    assert_eq!(list.kit, sandhill_proto::ReadsKit::TenxV2);
    approve(Path::new(&cell_study), cell_plan.clone()).unwrap();
    let receiving: ReadsReferenceSend = client
        .call(Call::ReadsReferenceSend {
            project: cell_study.clone(),
            pipeline: false,
        })
        .await
        .unwrap();
    assert_eq!(receiving.files.len(), 3);
    assert_eq!(receiving.barcode_kits, [list.kit]);
    let download: ReadsReferenceFetchPlan = client
        .call(Call::PlanReadsReferenceFetch {
            reference: receiving.reference.clone(),
            barcode_kits: receiving.barcode_kits,
            source_files: Some(Vec::new()),
        })
        .await
        .unwrap();
    assert_eq!(download.download_bytes, list.bytes);
    assert_eq!(
        download.files[0].sha256.as_deref(),
        Some(list.sha256.as_str())
    );
    let error = client
        .call::<ReadsReferenceSendFile>(Call::ReceiveReadsReferenceChunk {
            project: cell_study,
            reference: receiving.reference,
            file: format!("{}.txt", sandhill_proto::ReadsKit::TenxV4.barcode_name()),
            chunk: ReadsReferenceChunk {
                offset: 0,
                data: "dGlueQ==".into(),
            },
            pipeline: false,
        })
        .await
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("isn't part of the approved reference or barcode lists")
    );

    serving.abort();
    let _ = serving.await;
}
